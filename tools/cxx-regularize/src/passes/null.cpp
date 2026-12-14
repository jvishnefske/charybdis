// Pass null: a nullable pointer to a constant scalar becomes a
// std::optional of the value (docs/cxx-passes.md).
//
//   int orDefault(const int *limit) { return limit == nullptr ? 10 : *limit; }
//   orDefault(&cap);  orDefault(nullptr);
// becomes
//   int orDefault(std::optional<std::int32_t> limit) { return limit == std::nullopt ? 10 : *limit; }
//   orDefault(cap);  orDefault(std::nullopt);
//
// The general rewrite (a pointer parameter checked against null becomes an
// optional by value) is not sound: the copy is taken at the call, so it
// breaks aliasing when the callee writes through the pointer, or when the
// pointee changes during the call (the callee writes to it through another
// name, or calls code that does), and it reads the pointee at the call even
// when the callee would not have (an uninitialised object, legally passed
// by address, would be read). The pass rewrites only the restricted form
// where none of that can happen. A parameter `const T *p` becomes
// `std::optional<T> p` only when:
// - T is an arithmetic or enumeration type (a scalar: copying it is
//   reading its value, nothing else), not volatile;
// - every use of p in the body is a read `*p`, a comparison `p == nullptr` /
//   `p != nullptr` (either order), or p as a condition (if, while, for, ?:,
//   !, &&, ||); at least one is a null check;
// - the body has no goto, and every call, construction, new, delete,
//   throw, and write to anything but a non-reference local of the function
//   comes after the last use of p in the source and shares no loop with a
//   use of p: so between the call and the last read of *p no code runs that
//   could change the pointee, and the callee cannot write through a pointer
//   to const without a use outside this list;
// - the signature may change (pointers.hpp), the parameter has no default
//   argument, and every call passes `nullptr` or `&x` for a non-reference,
//   non-volatile variable x of type T that is a parameter, has static
//   storage, or has an initializer: so x holds a determinate value, and
//   copying it at the call is defined.
// Then at a call with `&x`, the optional holds the value of x at the call,
// which is the value every `*p` read in the original (nothing writes x in
// between); `p == nullptr` and `p` as a condition give the same truth
// values as `p == std::nullopt` and the optional's explicit bool; at a call
// with nullptr, the optional is empty, the checks agree, and `*p` was
// undefined in the original and aborts in the rewrite (standard library
// hardening checks optional's operator*).
//
// Refused, with a finding [RW-CXX-NULL], for every null-checked pointer
// parameter outside that form.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"
#include "pointers.hpp"

#include "clang/AST/ExprCXX.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/AST/StmtCXX.h"
#include "clang/Lex/Lexer.h"

#include <algorithm>
#include <cctype>
#include <optional>
#include <string>
#include <vector>

using namespace clang;

namespace {

std::string lineOf(const cxxr::Session &S, SourceLocation L) {
  return std::to_string(S.SM.getPresumedLoc(S.SM.getExpansionLoc(L)).getLine());
}

bool isNull(const Expr *E) { return isa<CXXNullPtrLiteralExpr>(E->IgnoreParenImpCasts()); }

bool isLoop(const Stmt *St) {
  return isa<ForStmt>(St) || isa<WhileStmt>(St) || isa<DoStmt>(St) || isa<CXXForRangeStmt>(St);
}

// The effects in a function body that could change a pointee or run other
// code, and the loops of the body.
class Effects : public RecursiveASTVisitor<Effects> {
public:
  explicit Effects(const FunctionDecl *FD) : FD(FD) { TraverseStmt(FD->getBody()); }

  std::vector<const Stmt *> List;
  std::vector<const Stmt *> Loops;
  bool Goto = false;

  bool VisitStmt(Stmt *St) {
    if (isLoop(St)) {
      Loops.push_back(St);
    }
    if (isa<GotoStmt>(St) || isa<IndirectGotoStmt>(St)) {
      Goto = true;
    }
    if (effect(St)) {
      List.push_back(St);
    }
    return true;
  }

private:
  const FunctionDecl *FD;

  [[nodiscard]] bool effect(const Stmt *St) const {
    if (isa<CallExpr>(St) || isa<CXXNewExpr>(St) || isa<CXXDeleteExpr>(St) || isa<CXXThrowExpr>(St) ||
        isa<GCCAsmStmt>(St) || isa<LambdaExpr>(St)) {
      return true;
    }
    if (const auto *CE = dyn_cast<CXXConstructExpr>(St)) {
      return !CE->getConstructor()->isTrivial();
    }
    if (const auto *BO = dyn_cast<BinaryOperator>(St); BO != nullptr && BO->isAssignmentOp()) {
      return !localTarget(BO->getLHS());
    }
    if (const auto *UO = dyn_cast<UnaryOperator>(St); UO != nullptr && UO->isIncrementDecrementOp()) {
      return !localTarget(UO->getSubExpr());
    }
    return false;
  }

  // A non-reference local of this function, or one of its by-value
  // parameters of non-pointer type.
  bool localTarget(const Expr *E) const {
    const auto *Ref = dyn_cast<DeclRefExpr>(E->IgnoreParenImpCasts());
    const auto *VD = Ref == nullptr ? nullptr : dyn_cast<VarDecl>(Ref->getDecl());
    if (VD == nullptr || Ref->refersToEnclosingVariableOrCapture() || VD->getType()->isReferenceType() ||
        !VD->hasLocalStorage() || VD->getParentFunctionOrMethod() != FD) {
      return false;
    }
    return !isa<ParmVarDecl>(VD) || !VD->getType()->isPointerType();
  }
};

class Null {
public:
  explicit Null(cxxr::Session &S) : S(S), Calls(S.Ctx) {}

  void run() {
    for (const Decl *D : S.Ctx.getTranslationUnitDecl()->decls()) {
      visitDecl(D);
    }
  }

private:
  cxxr::Session &S;
  cxxr::ptr::CallIndex Calls;

  void visitDecl(const Decl *D) {
    if (const auto *NS = dyn_cast<NamespaceDecl>(D)) {
      for (const Decl *Inner : NS->decls()) {
        visitDecl(Inner);
      }
      return;
    }
    const auto *FD = dyn_cast<FunctionDecl>(D);
    if (FD == nullptr || !FD->doesThisDeclarationHaveABody() || !S.inMainFile(FD)) {
      return;
    }
    for (unsigned I = 0; I < FD->getNumParams(); ++I) {
      param(FD, I);
    }
  }

  [[nodiscard]] unsigned offset(SourceLocation L) const {
    return S.SM.getFileOffset(S.SM.getExpansionLoc(L));
  }

  [[nodiscard]] bool contains(const Stmt *Outer, SourceLocation L) const {
    const unsigned O = offset(L);
    return offset(Outer->getBeginLoc()) <= O && O <= offset(Outer->getEndLoc());
  }

  // Whether the use is p as a condition.
  [[nodiscard]] bool condition(const Stmt *Use) const {
    const auto *ICE = dyn_cast_or_null<ImplicitCastExpr>(Use);
    if (ICE == nullptr || ICE->getCastKind() != CK_PointerToBoolean) {
      return false;
    }
    const Stmt *Below = nullptr;
    const Stmt *P = cxxr::ptr::parentSkippingParens(S, ICE, Below);
    if (const auto *If = dyn_cast_or_null<IfStmt>(P)) {
      return If->getCond() == Below;
    }
    if (const auto *W = dyn_cast_or_null<WhileStmt>(P)) {
      return W->getCond() == Below;
    }
    if (const auto *F = dyn_cast_or_null<ForStmt>(P)) {
      return F->getCond() == Below;
    }
    if (const auto *Do = dyn_cast_or_null<DoStmt>(P)) {
      return Do->getCond() == Below;
    }
    if (const auto *CO = dyn_cast_or_null<ConditionalOperator>(P)) {
      return CO->getCond() == Below;
    }
    if (const auto *UO = dyn_cast_or_null<UnaryOperator>(P)) {
      return UO->getOpcode() == UO_LNot;
    }
    if (const auto *BO = dyn_cast_or_null<BinaryOperator>(P)) {
      return BO->getOpcode() == BO_LAnd || BO->getOpcode() == BO_LOr;
    }
    return false;
  }

  void param(const FunctionDecl *FD, unsigned I) {
    const ParmVarDecl *P = FD->getParamDecl(I);
    if (!P->getType()->isPointerType() || P->getName().empty()) {
      return;
    }
    const QualType Pointee = P->getType()->getPointeeType();
    cxxr::ptr::Edits E(S);
    bool Checked = false;
    std::optional<std::string> Why;
    std::vector<SourceLocation> UseLocs;
    for (const DeclRefExpr *Ref : cxxr::refsTo(FD->getBody(), P)) {
      UseLocs.push_back(Ref->getLocation());
      const std::string At = " at line " + lineOf(S, Ref->getLocation());
      const Stmt *Child = nullptr;
      const Stmt *Use =
          Ref->refersToEnclosingVariableOrCapture() ? nullptr : cxxr::ptr::valueConsumer(S, Ref, Child);
      if (const auto *BO = dyn_cast_or_null<BinaryOperator>(Use);
          BO != nullptr && (BO->getOpcode() == BO_EQ || BO->getOpcode() == BO_NE)) {
        const Expr *Other = BO->getLHS() == Child ? BO->getRHS() : BO->getLHS();
        if (isNull(Other)) {
          Checked = true;
          E.replaceTokens(Other->IgnoreParenImpCasts()->getSourceRange(), "std::nullopt");
          continue;
        }
      }
      if (condition(Use)) {
        Checked = true;
        continue;
      }
      if (const auto *UO = dyn_cast_or_null<UnaryOperator>(Use);
          UO != nullptr && UO->getOpcode() == UO_Deref) {
        const Stmt *Below = nullptr;
        const auto *Read = dyn_cast_or_null<ImplicitCastExpr>(cxxr::ptr::parentSkippingParens(S, UO, Below));
        if (Read != nullptr && Read->getCastKind() == CK_LValueToRValue) {
          continue;
        }
        Why = Why ? Why : "its pointee is used other than read" + At;
        continue;
      }
      Why = Why ? Why : "it is used other than read, null-checked or tested" + At;
    }
    if (!Checked) {
      // Not a nullable parameter: the outptr pass's concern.
      return;
    }
    auto refuse = [&](const std::string &Reason) {
      S.finding(P->getLocation(), "nullable parameter '" + P->getNameAsString() + "' kept: " + Reason);
    };
    const QualType T = Pointee.getUnqualifiedType();
    if (!Pointee.isConstQualified() || Pointee.isVolatileQualified() ||
        !(T->isArithmeticType() || T->isEnumeralType())) {
      refuse("it does not point to a constant scalar");
      return;
    }
    if (Why) {
      refuse(*Why);
      return;
    }
    if (const std::optional<std::string> R = cxxr::ptr::signatureRefusal(FD, S, Calls)) {
      refuse(*R);
      return;
    }
    // The effects of the body.
    const Effects Fx(FD);
    if (Fx.Goto) {
      refuse("the function has a goto");
      return;
    }
    unsigned Last = 0;
    for (const SourceLocation L : UseLocs) {
      Last = std::max(Last, offset(L));
    }
    for (const Stmt *X : Fx.List) {
      const std::string At = " at line " + lineOf(S, X->getBeginLoc());
      if (offset(X->getBeginLoc()) <= Last) {
        refuse("a call or write that could change the pointee comes before its last use" + At);
        return;
      }
      for (const Stmt *Loop : Fx.Loops) {
        if (!contains(Loop, X->getBeginLoc())) {
          continue;
        }
        for (const SourceLocation L : UseLocs) {
          if (contains(Loop, L)) {
            refuse("a call or write that could change the pointee shares a loop with its uses" + At);
            return;
          }
        }
      }
    }
    // Every declaration: `const T *p` -> `std::optional<T> p`.
    const std::optional<std::string> Spelled = cxxr::spellType(T, S.Ctx);
    if (!Spelled || !cxxr::ptr::usableSpelling(*Spelled)) {
      refuse("its pointee type has no spelling the tool trusts");
      return;
    }
    const llvm::StringRef Buf = S.SM.getBufferData(S.SM.getMainFileID());
    for (const ParmVarDecl *PD : cxxr::ptr::paramsAt(FD, I)) {
      if (PD->hasDefaultArg() || PD->hasUninstantiatedDefaultArg()) {
        refuse("it has a default argument");
        return;
      }
      const std::optional<PointerTypeLoc> PTL = cxxr::ptr::writtenPointer(PD);
      if (!PTL || !S.inMainFile(PD->getBeginLoc()) || !S.inMainFile(PTL->getStarLoc())) {
        refuse("its type is not written as 'const T *'");
        return;
      }
      const SourceLocation Star = PTL->getStarLoc();
      const unsigned After = S.SM.getFileOffset(Star) + 1;
      const bool NeedSpace = After < Buf.size() &&
                             (std::isalnum(static_cast<unsigned char>(Buf[After])) != 0 || Buf[After] == '_');
      E.replace(CharSourceRange::getCharRange(PD->getBeginLoc(), Star.getLocWithOffset(1)),
                "std::optional<" + *Spelled + ">" + (NeedSpace ? " " : ""));
    }
    // Every call: `&x` -> `x`, `nullptr` -> `std::nullopt`.
    for (const CallExpr *CE : Calls.calls(FD)) {
      if (I >= CE->getNumArgs()) {
        refuse("a call does not pass it");
        return;
      }
      // The copy of x is taken among the arguments, unsequenced with the
      // others: none may have an effect (it could write x).
      for (unsigned J = 0; J < CE->getNumArgs(); ++J) {
        if (J != I && cxxr::hasEffects(CE->getArg(J), S.Ctx)) {
          refuse("another argument of the call at line " + lineOf(S, CE->getBeginLoc()) +
                 " has side effects");
          return;
        }
      }
      const Expr *A = CE->getArg(I);
      if (isNull(A)) {
        E.replaceTokens(A->IgnoreParenImpCasts()->getSourceRange(), "std::nullopt");
        continue;
      }
      A = A->IgnoreParens();
      while (const auto *ICE = dyn_cast<ImplicitCastExpr>(A)) {
        if (ICE->getCastKind() != CK_NoOp) {
          break;
        }
        A = ICE->getSubExpr()->IgnoreParens();
      }
      const auto *UO = dyn_cast<UnaryOperator>(A);
      const auto *Ref = UO == nullptr ? nullptr : dyn_cast<DeclRefExpr>(UO->getSubExpr()->IgnoreParens());
      const auto *X = Ref == nullptr ? nullptr : dyn_cast<VarDecl>(Ref->getDecl());
      const bool Determinate = X != nullptr && (isa<ParmVarDecl>(X) || X->hasGlobalStorage() || X->hasInit());
      if (UO == nullptr || UO->getOpcode() != UO_AddrOf || !Determinate || X->getType()->isReferenceType() ||
          X->getType().isVolatileQualified() ||
          X->getType().getCanonicalType().getUnqualifiedType() != T.getCanonicalType()) {
        refuse("the call at line " + lineOf(S, CE->getBeginLoc()) +
               " passes neither nullptr nor the address of an initialised variable");
        return;
      }
      E.erase(UO->getOperatorLoc(), UO->getSubExpr()->getBeginLoc());
    }
    if (!E.ok()) {
      refuse("part of the rewrite is inside a macro expansion");
    } else if (!E.apply()) {
      refuse("the edit overlaps another edit");
    } else {
      S.ensureRuntime();
    }
  }
};

void run(cxxr::Session &S) { Null(S).run(); }

const cxxr::RegisterPass Reg("null", "nullable pointers to constant scalars -> std::optional", run);

} // namespace
