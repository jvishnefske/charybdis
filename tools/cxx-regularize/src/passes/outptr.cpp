// Pass outptr: a pointer parameter that is only dereferenced becomes a
// reference (docs/cxx-passes.md).
//
//   void split(int v, int *hi, int *lo) { *hi = v / 10; *lo = v % 10; }
//   split(42, &h, &l);
// becomes
//   void split(int v, int &hi, int &lo) { hi = v / 10; lo = v % 10; }
//   split(42, h, l);
//
// The proof. The parameter `T *p` is rewritten to `T &p` only when:
// - every use of p in the body is `*p` (read or written) or `p->m`; p is
//   never null-checked, compared, offset, subscripted, assigned, stored,
//   captured or passed on, so the only thing the body ever does with the
//   pointer value is to name the object it points to;
// - every call of the function is visible and rewritable (the signature
//   rules in pointers.hpp: whole program or internal linkage, every
//   declaration in the main file, never named other than as a callee, not
//   overloaded, not a template, not a member, not main), the parameter has no
//   default argument, and every call passes `&e` for an lvalue e, through at
//   most a qualification or derived-to-base conversion.
// At such a call the pointer is the address of the object e designates,
// never null and never past the end, and the call becomes `f(e)`: the
// reference binds to that same object (after the same derived-to-base
// adjustment). In the body, `*p` and the reference p designate the same
// object, and `p->m` and `p.m` the same member, so every read and every
// write touches the same object as before, in the same order. Evaluating `e`
// for the reference does exactly what evaluating it for `&e` did (the
// operand of `&` is evaluated as an lvalue in both). The rewrite edits only
// the `*` tokens, the `->` tokens, the `&` tokens of the calls, and the `*`
// of each declaration, so the edits never overlap.
//
// Refused, with a finding [RW-CXX-OUTPTR], for a parameter that is
// dereferenced: any other use of p, a call passing anything but `&lvalue`
// (`f(q)` with q a pointer would have to become `f(*q)`, which is undefined
// when q is null and the callee did not dereference on that path), a
// parameter written other than `T *p`, and a function whose signature may
// not change.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"
#include "pointers.hpp"

#include "clang/AST/ExprCXX.h"
#include "clang/Lex/Lexer.h"

#include <optional>
#include <string>

using namespace clang;

namespace {

class OutPtr {
public:
  explicit OutPtr(cxxr::Session &S) : S(S), Calls(S.Ctx) {}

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

  void param(const FunctionDecl *FD, unsigned I) {
    const ParmVarDecl *P = FD->getParamDecl(I);
    if (!P->getType()->isPointerType() || P->getName().empty()) {
      return;
    }
    const QualType Pointee = P->getType()->getPointeeType();
    if (Pointee->isFunctionType() || Pointee->isVoidType() || Pointee->isArrayType()) {
      return;
    }
    cxxr::ptr::Edits E(S);
    // The body: is p only dereferenced? Parameters that are never
    // dereferenced are not this pass's concern and get no finding.
    const std::vector<const DeclRefExpr *> Refs = cxxr::refsTo(FD->getBody(), P);
    bool Derefs = false;
    std::optional<std::string> Why;
    for (const DeclRefExpr *Ref : Refs) {
      const Stmt *Child = nullptr;
      const Stmt *Use =
          Ref->refersToEnclosingVariableOrCapture() ? nullptr : cxxr::ptr::valueConsumer(S, Ref, Child);
      if (const auto *UO = dyn_cast_or_null<UnaryOperator>(Use);
          UO != nullptr && UO->getOpcode() == UO_Deref) {
        Derefs = true;
        E.erase(UO->getOperatorLoc(), UO->getSubExpr()->getBeginLoc());
        continue;
      }
      if (const auto *ME = dyn_cast_or_null<MemberExpr>(Use);
          ME != nullptr && ME->isArrow() && ME->getBase() == Child) {
        Derefs = true;
        const SourceLocation Op = ME->getOperatorLoc();
        E.replace(CharSourceRange::getCharRange(Op, Op.getLocWithOffset(2)), ".");
        continue;
      }
      if (!Why) {
        const PresumedLoc PL = S.SM.getPresumedLoc(Ref->getLocation());
        Why = "it is used other than dereferenced at line " + std::to_string(PL.getLine());
      }
    }
    if (!Derefs) {
      return;
    }
    const std::string Name = "'" + P->getNameAsString() + "'";
    auto refuse = [&](const std::string &Reason) {
      S.finding(P->getLocation(), "pointer parameter " + Name + " kept: " + Reason);
    };
    if (Why) {
      refuse(*Why);
      return;
    }
    if (const std::optional<std::string> R = cxxr::ptr::signatureRefusal(FD, S, Calls)) {
      refuse(*R);
      return;
    }
    // Every declaration: `T *p` -> `T &p`.
    for (const ParmVarDecl *PD : cxxr::ptr::paramsAt(FD, I)) {
      if (PD->hasDefaultArg() || PD->hasUninstantiatedDefaultArg()) {
        refuse("it has a default argument");
        return;
      }
      const std::optional<PointerTypeLoc> PTL = cxxr::ptr::writtenPointer(PD);
      if (!PTL) {
        refuse("its type is not written as 'T *'");
        return;
      }
      const SourceLocation Star = PTL->getStarLoc();
      E.replace(CharSourceRange::getCharRange(Star, Star.getLocWithOffset(1)), "&");
    }
    // Every call: `&e` -> `e`.
    for (const CallExpr *CE : Calls.calls(FD)) {
      if (I >= CE->getNumArgs()) {
        refuse("a call does not pass it");
        return;
      }
      const Expr *A = CE->getArg(I)->IgnoreParens();
      while (const auto *ICE = dyn_cast<ImplicitCastExpr>(A)) {
        const CastKind K = ICE->getCastKind();
        if (K != CK_NoOp && K != CK_DerivedToBase && K != CK_UncheckedDerivedToBase) {
          break;
        }
        A = ICE->getSubExpr()->IgnoreParens();
      }
      const auto *UO = dyn_cast<UnaryOperator>(A);
      if (UO == nullptr || UO->getOpcode() != UO_AddrOf) {
        const PresumedLoc PL = S.SM.getPresumedLoc(S.SM.getExpansionLoc(CE->getBeginLoc()));
        refuse("the call at line " + std::to_string(PL.getLine()) + " does not pass '&lvalue'");
        return;
      }
      E.erase(UO->getOperatorLoc(), UO->getSubExpr()->getBeginLoc());
    }
    if (!E.ok()) {
      refuse("part of the rewrite is inside a macro expansion");
      return;
    }
    if (!E.apply()) {
      refuse("the edit overlaps another edit");
    }
  }
};

void run(cxxr::Session &S) { OutPtr(S).run(); }

const cxxr::RegisterPass Reg("outptr", "pointer parameters only dereferenced -> references", run);

} // namespace
