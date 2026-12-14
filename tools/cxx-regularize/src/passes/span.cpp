// Pass span: a pointer parameter used only by subscript becomes a span of
// the caller's whole array (docs/cxx-passes.md).
//
//   int sum(const int *a, int n) { int s = 0; for (int i = 0; i < n; i++) s += a[i]; return s; }
//   int t[4] = {1, 2, 3, 4};  sum(t, 4);  sum(v.data(), 3);
// becomes
//   int sum(std::span<const int> a, int n) { ... a[i] ... }
//   sum(t, 4);  sum(v, 3);
//
// The proof. A parameter `T *p` becomes `std::span<T> p` only when:
// - every use of p in the body is a subscript `p[i]` (not under `&`), or p
//   passed as the argument of a parameter that becomes a span in the same
//   run, with the same element type up to an added const;
// - every call of the function is visible and rewritable (the signature
//   rules in pointers.hpp), the parameter has no default argument, and
//   every call passes, for p, one of: a C array of T with a constant bound
//   (it decayed to a pointer to its first element), `v.data()` for a
//   std::vector<T> or std::array<T, N> lvalue v (rewritten to `v`), or a
//   parameter of the calling function that becomes a span in the same run.
// The convertible parameters are the greatest set closed under these rules
// (a fixpoint over the translation unit: start from every candidate, drop
// the ones whose uses or calls fall outside the set, repeat).
// In the original, p points to the first element of an array object of
// some length L (the C array's bound, the vector's size, or inductively the
// caller's span), and `p[i]` is defined exactly when 0 <= i < L. In the
// rewrite, p is a span of that same whole object: data() is the same
// pointer and size() is L, so `p[i]` names the same element whenever the
// original was defined, and with the runtime's standard library hardening
// (docs/bijection.md 6.2) aborts when i is out of [0, L), where the original
// was undefined. A negative i converts to a huge size_t and aborts too. The
// length parameter is kept as it is: replacing n by p.size() would be wrong,
// since a caller may legally pass n smaller than the array. `&p[i]` is
// refused: forming the past-the-end address is not clearly undefined in the
// original, and would abort in the rewrite.
//
// Refused, with a finding [RW-CXX-SPAN], for a parameter that is
// subscripted: any other use of p, a call passing anything else (a pointer
// from new[], `a + 1`, `&x`, nullptr, a pointer variable), a parameter
// written other than `T *p`, and a function whose signature may not change.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"
#include "pointers.hpp"

#include "clang/AST/ExprCXX.h"
#include "clang/Lex/Lexer.h"

#include <cctype>
#include <map>
#include <optional>
#include <set>
#include <string>
#include <utility>
#include <vector>

using namespace clang;

namespace {

using Key = std::pair<const Decl *, unsigned>;

struct Candidate {
  const FunctionDecl *FD;
  unsigned I;
  const ParmVarDecl *P;
};

std::string lineOf(const cxxr::Session &S, SourceLocation L) {
  return std::to_string(S.SM.getPresumedLoc(S.SM.getExpansionLoc(L)).getLine());
}

bool sameElement(QualType A, QualType B) {
  return A.getCanonicalType().getUnqualifiedType() == B.getCanonicalType().getUnqualifiedType();
}

class Span {
public:
  explicit Span(cxxr::Session &S) : S(S), Calls(S.Ctx) {}

  void run() {
    for (const Decl *D : S.Ctx.getTranslationUnitDecl()->decls()) {
      collect(D);
    }
    // The greatest fixpoint.
    bool Changed = true;
    while (Changed) {
      Changed = false;
      for (const Candidate &C : Cands) {
        const Key K = key(C.FD, C.I);
        if (!Live.contains(K)) {
          continue;
        }
        if (std::optional<std::string> Why = check(C)) {
          Live.erase(K);
          Reasons[K] = *Why;
          Changed = true;
        }
      }
    }
    for (const Candidate &C : Cands) {
      const Key K = key(C.FD, C.I);
      if (!Live.contains(K)) {
        refuse(C, Reasons[K]);
        continue;
      }
      cxxr::ptr::Edits E(S);
      edit(C, E);
      if (!E.ok()) {
        refuse(C, "part of the rewrite is inside a macro expansion");
      } else if (!E.apply()) {
        refuse(C, "the edit overlaps another edit");
      } else {
        S.ensureRuntime();
      }
    }
  }

private:
  cxxr::Session &S;
  cxxr::ptr::CallIndex Calls;
  std::vector<Candidate> Cands;
  std::set<Key> Live;
  std::map<Key, std::string> Reasons;

  static Key key(const FunctionDecl *FD, unsigned I) { return {FD->getCanonicalDecl(), I}; }

  void refuse(const Candidate &C, const std::string &Why) {
    S.finding(C.P->getLocation(), "pointer parameter '" + C.P->getNameAsString() + "' kept: " + Why);
  }

  void collect(const Decl *D) {
    if (const auto *NS = dyn_cast<NamespaceDecl>(D)) {
      for (const Decl *Inner : NS->decls()) {
        collect(Inner);
      }
      return;
    }
    const auto *FD = dyn_cast<FunctionDecl>(D);
    if (FD == nullptr || !FD->doesThisDeclarationHaveABody() || !S.inMainFile(FD)) {
      return;
    }
    for (unsigned I = 0; I < FD->getNumParams(); ++I) {
      const ParmVarDecl *P = FD->getParamDecl(I);
      if (!P->getType()->isPointerType() || P->getName().empty()) {
        continue;
      }
      const QualType T = P->getType()->getPointeeType();
      if (!T->isObjectType() || T->isIncompleteType() || T->isArrayType() || T.isVolatileQualified()) {
        continue;
      }
      if (const auto *RD = T->getAsCXXRecordDecl(); RD != nullptr && RD->isAbstract()) {
        continue;
      }
      // Only parameters used as arrays are this pass's concern.
      bool Subscripted = false;
      for (const DeclRefExpr *Ref : cxxr::refsTo(FD->getBody(), P)) {
        const Stmt *Child = nullptr;
        const auto *ASE = dyn_cast_or_null<ArraySubscriptExpr>(cxxr::ptr::valueConsumer(S, Ref, Child));
        Subscripted = Subscripted || (ASE != nullptr && ASE->getLHS() == Child);
      }
      if (!Subscripted) {
        continue;
      }
      const Candidate C{.FD = FD, .I = I, .P = P};
      if (std::optional<std::string> Why = local(C)) {
        refuse(C, *Why);
        continue;
      }
      Cands.push_back(C);
      Live.insert(key(FD, I));
    }
  }

  // What does not depend on the other candidates.
  [[nodiscard]] std::optional<std::string> local(const Candidate &C) const {
    if (std::optional<std::string> Why = cxxr::ptr::signatureRefusal(C.FD, S, Calls)) {
      return Why;
    }
    for (const ParmVarDecl *PD : cxxr::ptr::paramsAt(C.FD, C.I)) {
      if (PD->hasDefaultArg() || PD->hasUninstantiatedDefaultArg()) {
        return "it has a default argument";
      }
      if (!cxxr::ptr::writtenPointer(PD)) {
        return "its type is not written as 'T *'";
      }
    }
    return std::nullopt;
  }

  [[nodiscard]] std::optional<std::string> check(const Candidate &C) const {
    const QualType T = C.P->getType()->getPointeeType();
    for (const DeclRefExpr *Ref : cxxr::refsTo(C.FD->getBody(), C.P)) {
      const std::string At = " at line " + lineOf(S, Ref->getLocation());
      if (Ref->refersToEnclosingVariableOrCapture()) {
        return "it is captured by a lambda" + At;
      }
      const Stmt *Child = nullptr;
      const Stmt *Use = cxxr::ptr::valueConsumer(S, Ref, Child);
      if (const auto *ASE = dyn_cast_or_null<ArraySubscriptExpr>(Use);
          ASE != nullptr && ASE->getLHS() == Child) {
        const Stmt *Below = nullptr;
        const auto *UO = dyn_cast_or_null<UnaryOperator>(cxxr::ptr::parentSkippingParens(S, ASE, Below));
        if (UO != nullptr && UO->getOpcode() == UO_AddrOf) {
          return "the address of an element is taken" + At;
        }
        continue;
      }
      // Passed on, through at most a qualification conversion, to a
      // parameter that becomes a span too.
      while (const auto *ICE = dyn_cast_or_null<ImplicitCastExpr>(Use)) {
        if (ICE->getCastKind() != CK_NoOp) {
          break;
        }
        Use = cxxr::ptr::parentSkippingParens(S, ICE, Child);
      }
      if (const auto *CE = dyn_cast_or_null<CallExpr>(Use)) {
        const FunctionDecl *G = CE->getDirectCallee();
        for (unsigned J = 0; G != nullptr && J < CE->getNumArgs() && J < G->getNumParams(); ++J) {
          if (CE->getArg(J) == Child && Live.contains(key(G, J)) &&
              sameElement(G->getParamDecl(J)->getType()->getPointeeType(), T)) {
            Use = nullptr;
          }
        }
        if (Use == nullptr) {
          continue;
        }
      }
      return "it is used other than by subscript" + At;
    }
    for (const CallExpr *CE : Calls.calls(C.FD)) {
      if (C.I >= CE->getNumArgs()) {
        return "a call does not pass it";
      }
      if (!argument(CE, CE->getArg(C.I), T)) {
        return "the call at line " + lineOf(S, CE->getBeginLoc()) +
               " does not pass a whole array (a C array, a vector's or array's data(), or a span "
               "parameter)";
      }
    }
    return std::nullopt;
  }

  // The std::vector<T> or std::array<T, N> lvalue whose data() the argument
  // is, or null.
  static const Expr *dataObject(const Expr *A, QualType T) {
    const auto *MCE = dyn_cast<CXXMemberCallExpr>(A);
    if (MCE == nullptr || MCE->getNumArgs() != 0) {
      return nullptr;
    }
    const CXXMethodDecl *M = MCE->getMethodDecl();
    const auto *ME = dyn_cast<MemberExpr>(MCE->getCallee()->IgnoreParens());
    if (M == nullptr || ME == nullptr || ME->isArrow() || M->getName() != "data") {
      return nullptr;
    }
    const auto *Spec = dyn_cast<ClassTemplateSpecializationDecl>(M->getParent());
    if (Spec == nullptr || !Spec->isInStdNamespace() ||
        (Spec->getName() != "vector" && Spec->getName() != "array")) {
      return nullptr;
    }
    const TemplateArgumentList &Args = Spec->getTemplateArgs();
    if (Args.size() == 0 || Args[0].getKind() != TemplateArgument::Type ||
        !sameElement(Args[0].getAsType(), T)) {
      return nullptr;
    }
    const Expr *Obj = ME->getBase();
    if (!Obj->isGLValue() || Obj->HasSideEffects(MCE->getMethodDecl()->getASTContext(), true)) {
      return nullptr;
    }
    return Obj;
  }

  bool argument(const CallExpr *CE, const Expr *A, QualType T) const {
    A = A->IgnoreParens();
    while (const auto *ICE = dyn_cast<ImplicitCastExpr>(A)) {
      if (ICE->getCastKind() != CK_NoOp) {
        break;
      }
      A = ICE->getSubExpr()->IgnoreParens();
    }
    if (const auto *ICE = dyn_cast<ImplicitCastExpr>(A)) {
      const Expr *Sub = ICE->getSubExpr()->IgnoreParens();
      if (ICE->getCastKind() == CK_ArrayToPointerDecay) {
        if (!isa<DeclRefExpr>(Sub) && !isa<MemberExpr>(Sub)) {
          return false;
        }
        const ConstantArrayType *AT = S.Ctx.getAsConstantArrayType(Sub->getType());
        return AT != nullptr && !AT->getSize().isZero() && sameElement(AT->getElementType(), T);
      }
      if (ICE->getCastKind() == CK_LValueToRValue) {
        const auto *Ref = dyn_cast<DeclRefExpr>(Sub);
        const auto *Q = Ref == nullptr ? nullptr : dyn_cast<ParmVarDecl>(Ref->getDecl());
        if (Q == nullptr || Ref->refersToEnclosingVariableOrCapture()) {
          return false;
        }
        const auto *G = dyn_cast<FunctionDecl>(Q->getDeclContext());
        const FunctionDecl *Encl = S.enclosingFunction(CE);
        return G != nullptr && Encl != nullptr && G->getCanonicalDecl() == Encl->getCanonicalDecl() &&
               Live.contains(key(G, Q->getFunctionScopeIndex())) &&
               sameElement(Q->getType()->getPointeeType(), T);
      }
      return false;
    }
    return dataObject(A, T) != nullptr;
  }

  void edit(const Candidate &C, cxxr::ptr::Edits &E) const {
    const llvm::StringRef Buf = S.SM.getBufferData(S.SM.getMainFileID());
    for (const ParmVarDecl *PD : cxxr::ptr::paramsAt(C.FD, C.I)) {
      const SourceLocation Begin = PD->getBeginLoc();
      const std::optional<PointerTypeLoc> PTL = cxxr::ptr::writtenPointer(PD);
      const SourceLocation Star = PTL ? PTL->getStarLoc() : SourceLocation();
      if (!PTL || !S.inMainFile(Begin) || !S.inMainFile(Star)) {
        E.replace({}, "");
        return;
      }
      const std::string Elem =
          llvm::StringRef(S.text(CharSourceRange::getCharRange(Begin, Star))).trim().str();
      const unsigned After = S.SM.getFileOffset(Star) + 1;
      const bool NeedSpace = After < Buf.size() &&
                             (std::isalnum(static_cast<unsigned char>(Buf[After])) != 0 || Buf[After] == '_');
      E.replace(CharSourceRange::getCharRange(Begin, Star.getLocWithOffset(1)),
                "std::span<" + Elem + ">" + (NeedSpace ? " " : ""));
    }
    const QualType T = C.P->getType()->getPointeeType();
    for (const CallExpr *CE : Calls.calls(C.FD)) {
      const Expr *A = CE->getArg(C.I)->IgnoreParens();
      while (const auto *ICE = dyn_cast<ImplicitCastExpr>(A)) {
        if (ICE->getCastKind() != CK_NoOp) {
          break;
        }
        A = ICE->getSubExpr()->IgnoreParens();
      }
      if (const Expr *Obj = dataObject(A, T)) {
        // `v.data()` -> `v`.
        const SourceLocation From = Lexer::getLocForEndOfToken(Obj->getEndLoc(), 0, S.SM, S.LO);
        const SourceLocation To = Lexer::getLocForEndOfToken(A->getEndLoc(), 0, S.SM, S.LO);
        E.erase(From, To);
      }
    }
  }
};

void run(cxxr::Session &S) { Span(S).run(); }

const cxxr::RegisterPass Reg("span", "pointer parameters used as arrays -> std::span of the whole array",
                             run);

} // namespace
