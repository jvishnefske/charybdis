// Pass heap: a local that owns one allocation becomes a std::unique_ptr or
// a std::vector, and its delete goes (docs/cxx-passes.md).
//
//   Point *p = new Point(1, 2);            std::unique_ptr<Point> p = std::make_unique<Point>(1, 2);
//   ... p->x ... *p ...              ->     ... p->x ... *p ...
//   delete p;                               (removed)
//   int *buf = new int[n];                  std::vector<int> buf(static_cast<std::size_t>(n));
//   ... buf[i] ...                          ... buf[i] ...
//   delete[] buf;                           (removed)
//
// The proof. A declaration `T *p = new T(args);` (or `new T`, `new T()`,
// `new T{}`; for arrays `new T[n]`, `new T[n]()`, `new T[n]{}`) of a
// non-static local is rewritten only when:
// - p's pointee type is the allocated type, with no placement arguments
//   and the global allocation and deallocation functions (no class-specific
//   operator new/delete, no replacement of the global ones in the file), so
//   allocating and freeing have no observable effect;
// - every use of p other than the delete is `*p` or `p->m` (`p[i]`, not
//   under `&`, for arrays): the raw pointer value is never copied, passed,
//   compared, reassigned, returned or captured, so the owner's identity is
//   never observed and nothing else can free or reach the object;
// - there is exactly one `delete p;` (`delete[] p;` for arrays), it is a
//   statement of the compound statement that declares p, after the
//   declaration, and p is not used after it;
// - the arguments have no side effects and are neither braced lists nor
//   class temporaries: then evaluating them before the allocation (as
//   make_unique does) instead of after it (as new does) is unobservable,
//   and forwarding them by reference performs the same conversions and
//   copies as the new-initializer did, with no extra move;
// - and either the allocated type (the element type for arrays) is
//   trivially destructible, so destroying and freeing it at the end of the
//   scope instead of at the delete, or on a path that leaked in the
//   original, has no observable effect; or the delete is the last
//   statement of the compound statement, no return, goto, throw or break or
//   continue that leaves it lies between the declaration and the delete, no
//   local with a non-trivial destructor is declared between them, and the
//   file has no try block (so an exception ends the program without
//   unwinding, in both versions): then the destructor runs at the same
//   point, after the same statements, as the delete did.
// `std::make_unique<T>(args)` initialises with `new T(args)`, the same
// direct initialisation. `new T` default-initialises where make_unique
// value-initialises: they differ only in the values of members a
// default-initialised object leaves indeterminate, which a program without
// undefined behaviour does not read before writing them. For arrays,
// `std::vector<T>(n)` value-initialises n elements constructed in order,
// as `new T[n]` default-initialises them, with the same caveat; n is
// evaluated once, before the allocation, in both; the file must have no
// try block, so that a bad size (bad_array_new_length in one,
// length_error in the other) ends both programs the same way; elements must
// be trivially destructible (a vector destroys its elements first to last,
// delete[] last to first) and not bool (std::vector<bool> is not an array).
// `p[i]` is then std::vector::operator[], which with the runtime's
// standard library hardening aborts exactly where the original subscript
// was out of bounds of the allocation, which was undefined.
//
// Refused, with a finding [RW-CXX-HEAP], for every local initialised by a
// new-expression that does not meet these rules.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"
#include "pointers.hpp"

#include "clang/AST/ExprCXX.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/AST/StmtCXX.h"
#include "clang/Lex/Lexer.h"

#include <algorithm>
#include <optional>
#include <string>
#include <vector>

using namespace clang;

namespace {

std::string lineOf(const cxxr::Session &S, SourceLocation L) {
  return std::to_string(S.SM.getPresumedLoc(S.SM.getExpansionLoc(L)).getLine());
}

// Whether a statement can leave the enclosing compound statement other than
// by finishing it: return, goto, throw, co_return, or a break / continue
// that is not inside a loop (or, for break, a switch) nested in it.
bool leaves(const Stmt *St, bool InLoop, bool InSwitch) {
  if (St == nullptr) {
    return false;
  }
  if (isa<ReturnStmt>(St) || isa<GotoStmt>(St) || isa<IndirectGotoStmt>(St) || isa<CXXThrowExpr>(St) ||
      isa<CoreturnStmt>(St)) {
    return true;
  }
  if (isa<BreakStmt>(St)) {
    return !InLoop && !InSwitch;
  }
  if (isa<ContinueStmt>(St)) {
    return !InLoop;
  }
  if (isa<LambdaExpr>(St)) {
    return false;
  }
  const bool Loop = isa<ForStmt>(St) || isa<WhileStmt>(St) || isa<DoStmt>(St) || isa<CXXForRangeStmt>(St);
  const bool Switch = isa<SwitchStmt>(St);
  return std::ranges::any_of(St->children(),
                             [&](const Stmt *C) { return leaves(C, InLoop || Loop, InSwitch || Switch); });
}

class Heap : public RecursiveASTVisitor<Heap> {
public:
  explicit Heap(cxxr::Session &S)
      : S(S), Replaced(cxxr::ptr::replacesGlobalAllocation(S)), HasTry(cxxr::ptr::TryFinder(S).found()) {}

  bool VisitCompoundStmt(CompoundStmt *C) {
    if (!S.inMainFile(C->getBeginLoc())) {
      return true;
    }
    for (const Stmt *St : C->body()) {
      const auto *DS = dyn_cast<DeclStmt>(St);
      if (DS == nullptr || !DS->isSingleDecl()) {
        continue;
      }
      const auto *VD = dyn_cast<VarDecl>(DS->getSingleDecl());
      if (VD == nullptr || VD->getInit() == nullptr || !VD->getType()->isPointerType()) {
        continue;
      }
      const auto *NE = dyn_cast<CXXNewExpr>(VD->getInit()->IgnoreImplicit());
      if (NE == nullptr) {
        continue;
      }
      cxxr::ptr::Edits E(S);
      if (const std::optional<std::string> Why = rewrite(C, DS, VD, NE, E)) {
        S.finding(VD->getLocation(), "owning pointer '" + VD->getNameAsString() + "' kept: " + *Why);
      } else if (!E.ok()) {
        S.finding(VD->getLocation(), "owning pointer '" + VD->getNameAsString() +
                                         "' kept: part of the rewrite is inside a macro expansion");
      } else if (!E.apply()) {
        S.finding(VD->getLocation(),
                  "owning pointer '" + VD->getNameAsString() + "' kept: the edit overlaps another edit");
      } else {
        S.ensureRuntime();
      }
    }
    return true;
  }

private:
  cxxr::Session &S;
  bool Replaced;
  bool HasTry;

  // The arguments of the new-initializer, as written.
  static std::vector<const Expr *> arguments(const CXXNewExpr *NE) {
    std::vector<const Expr *> Out;
    const Expr *Init = NE->getInitializer();
    if (Init == nullptr) {
      return Out;
    }
    Init = Init->IgnoreImplicit();
    if (const auto *CE = dyn_cast<CXXConstructExpr>(Init)) {
      for (const Expr *A : CE->arguments()) {
        if (!isa<CXXDefaultArgExpr>(A)) {
          Out.push_back(A);
        }
      }
    } else if (const auto *PL = dyn_cast<CXXParenListInitExpr>(Init)) {
      for (const Expr *A : PL->getInitExprs()) {
        Out.push_back(A);
      }
    } else if (const auto *PLE = dyn_cast<ParenListExpr>(Init)) {
      for (unsigned I = 0; I < PLE->getNumExprs(); ++I) {
        Out.push_back(PLE->getExpr(I));
      }
    } else if (!isa<ImplicitValueInitExpr>(Init) && !isa<InitListExpr>(Init)) {
      Out.push_back(Init);
    }
    return Out;
  }

  [[nodiscard]] std::optional<std::string> argument(const Expr *A) const {
    const Expr *W = A->IgnoreImplicit();
    // A copy of an lvalue into a by-value parameter is written as the
    // lvalue; make_unique makes the same copy from the forwarded reference.
    if (const auto *CE = dyn_cast<CXXConstructExpr>(W); CE != nullptr && CE->getNumArgs() == 1 &&
                                                        CE->getConstructor()->isCopyOrMoveConstructor() &&
                                                        !isa<CXXTemporaryObjectExpr>(CE)) {
      W = CE->getArg(0)->IgnoreImplicit();
    }
    if (isa<InitListExpr>(W)) {
      return std::string("an argument is a braced list");
    }
    if (W->getType()->isRecordType() && W->isPRValue()) {
      return std::string("an argument is a temporary of class type (make_unique would move it once more)");
    }
    if (cxxr::hasEffects(W, S.Ctx)) {
      return std::string("an argument has side effects (make_unique evaluates it before allocating)");
    }
    return std::nullopt;
  }

  std::optional<std::string> rewrite(const CompoundStmt *C, const DeclStmt *DS, const VarDecl *VD,
                                     const CXXNewExpr *NE, cxxr::ptr::Edits &E) const {
    if (!VD->hasLocalStorage() || isa<ParmVarDecl>(VD)) {
      return std::string("it is not an automatic local");
    }
    const bool Array = NE->isArray();
    const QualType T = NE->getAllocatedType();
    if (NE->getNumPlacementArgs() != 0) {
      return std::string("it uses placement new");
    }
    if (isa<CXXMethodDecl>(NE->getOperatorNew()) || Replaced) {
      return std::string("allocation goes through an operator new the program defines");
    }
    if (T.hasQualifiers() || VD->getType()->getPointeeType().getCanonicalType() != T.getCanonicalType()) {
      return std::string("the pointer's type is not exactly a pointer to the allocated type");
    }
    const std::optional<std::string> Spelled = cxxr::spellType(T, S.Ctx);
    if (!Spelled || !cxxr::ptr::usableSpelling(*Spelled)) {
      return std::string("the allocated type has no spelling the tool trusts");
    }
    if (NE->getInitializationStyle() == CXXNewInitializationStyle::Braces) {
      const auto *ILE = dyn_cast_or_null<InitListExpr>(NE->getInitializer());
      if (ILE == nullptr || ILE->getNumInits() != 0) {
        const auto *CE = dyn_cast_or_null<CXXConstructExpr>(NE->getInitializer());
        if (CE == nullptr || CE->getNumArgs() != 0) {
          return std::string("it is initialised from a braced list with elements");
        }
      }
    }
    const std::vector<const Expr *> Args = Array ? std::vector<const Expr *>() : arguments(NE);
    for (const Expr *A : Args) {
      if (std::optional<std::string> Why = argument(A)) {
        return Why;
      }
    }
    if (Array) {
      if (T->isBooleanType()) {
        return std::string("std::vector<bool> is not an array of bool");
      }
      if (T.isDestructedType() != QualType::DK_none) {
        return std::string("its elements have a destructor (a vector destroys them in the other order)");
      }
      if (HasTry) {
        return std::string("the file has a try block (a bad size throws a different exception)");
      }
      if (NE->getInitializationStyle() == CXXNewInitializationStyle::Parens &&
          NE->getInitializer() != nullptr && !isa<ImplicitValueInitExpr>(NE->getInitializer()) &&
          !isa<CXXConstructExpr>(NE->getInitializer())) {
        return std::string("its elements are initialised from a list");
      }
    }
    // The uses.
    const CXXDeleteExpr *Delete = nullptr;
    std::vector<const DeclRefExpr *> Others;
    for (const DeclRefExpr *Ref : cxxr::refsTo(C, VD)) {
      if (Ref->refersToEnclosingVariableOrCapture()) {
        return "it is captured by a lambda at line " + lineOf(S, Ref->getLocation());
      }
      const Stmt *Child = nullptr;
      const Stmt *Use = cxxr::ptr::valueConsumer(S, Ref, Child);
      if (const auto *DE = dyn_cast_or_null<CXXDeleteExpr>(Use)) {
        if (Delete != nullptr) {
          return std::string("it is deleted more than once");
        }
        Delete = DE;
        continue;
      }
      Others.push_back(Ref);
      const std::string At = " at line " + lineOf(S, Ref->getLocation());
      if (Array) {
        const auto *ASE = dyn_cast_or_null<ArraySubscriptExpr>(Use);
        if (ASE == nullptr || ASE->getLHS() != Child) {
          return "it is used other than by subscript" + At;
        }
        const Stmt *Below = nullptr;
        const auto *UO = dyn_cast_or_null<UnaryOperator>(cxxr::ptr::parentSkippingParens(S, ASE, Below));
        if (UO != nullptr && UO->getOpcode() == UO_AddrOf) {
          return "the address of an element is taken" + At;
        }
        continue;
      }
      const auto *UO = dyn_cast_or_null<UnaryOperator>(Use);
      const auto *ME = dyn_cast_or_null<MemberExpr>(Use);
      const bool Deref = UO != nullptr && UO->getOpcode() == UO_Deref;
      const bool Arrow = ME != nullptr && ME->isArrow() && ME->getBase() == Child;
      if (!Deref && !Arrow) {
        return "the pointer itself is used (not only *p or p->m)" + At;
      }
    }
    if (Delete == nullptr) {
      return std::string("it is never deleted");
    }
    if (Delete->isArrayForm() != Array) {
      return std::string("its delete does not match its new");
    }
    if (isa<CXXMethodDecl>(Delete->getOperatorDelete()) || Replaced) {
      return std::string("deallocation goes through an operator delete the program defines");
    }
    if (S.parentStmt(Delete) != C) {
      return "its delete at line " + lineOf(S, Delete->getBeginLoc()) +
             " is not a statement of the block that declares it";
    }
    const unsigned DeleteOff = S.SM.getFileOffset(S.SM.getExpansionLoc(Delete->getBeginLoc()));
    for (const DeclRefExpr *Ref : Others) {
      if (S.SM.getFileOffset(S.SM.getExpansionLoc(Ref->getLocation())) > DeleteOff) {
        return "it is used after its delete at line " + lineOf(S, Ref->getLocation());
      }
    }
    if (T.isDestructedType() != QualType::DK_none) {
      // The destructor must run where the delete ran.
      if (C->body_back() != Delete) {
        return std::string("its type has a destructor and the delete is not the last statement of the block");
      }
      if (HasTry) {
        return std::string("its type has a destructor and the file has a try block");
      }
      bool After = false;
      for (const Stmt *St : C->body()) {
        if (St == DS) {
          After = true;
          continue;
        }
        if (!After || St == Delete) {
          continue;
        }
        if (leaves(St, false, false)) {
          return "its type has a destructor and the block may be left before the delete at line " +
                 lineOf(S, St->getBeginLoc());
        }
        if (const auto *Later = dyn_cast<DeclStmt>(St)) {
          for (const Decl *D : Later->decls()) {
            const auto *LV = dyn_cast<VarDecl>(D);
            if (LV != nullptr && LV->hasLocalStorage() &&
                LV->getType().isDestructedType() != QualType::DK_none) {
              return "its type has a destructor and '" + LV->getNameAsString() +
                     "', declared after it, would now be destroyed first";
            }
          }
        }
      }
    }
    // The edits.
    const SourceLocation Start = cxxr::ptr::typeStart(S, VD);
    if (Start.isInvalid()) {
      return std::string("its declaration has specifiers the tool does not rewrite");
    }
    if (Array) {
      const Expr *Size = *NE->getArraySize();
      const Expr *Written = Size->IgnoreImpCasts();
      std::string N = S.text(Written);
      if (N.empty()) {
        E.replace({}, "");
        return std::nullopt;
      }
      if (!isa<IntegerLiteral>(Written) && !cxxr::namesSize(Written->getType())) {
        N = "static_cast<std::size_t>(" + N + ")";
      }
      const SourceLocation End = Lexer::getLocForEndOfToken(VD->getEndLoc(), 0, S.SM, S.LO);
      E.replace(CharSourceRange::getCharRange(Start, End),
                "std::vector<" + *Spelled + "> " + VD->getNameAsString() + "(" + N + ")");
    } else {
      const std::string Const = VD->getType().isConstQualified() ? "const " : "";
      E.replace(CharSourceRange::getCharRange(Start, VD->getLocation()),
                Const + "std::unique_ptr<" + *Spelled + "> ");
      std::string Text;
      if (NE->getInitializationStyle() == CXXNewInitializationStyle::Parens) {
        const SourceRange Parens = NE->getDirectInitRange();
        if (Parens.isInvalid() || !S.inMainFile(Parens.getBegin()) || !S.inMainFile(Parens.getEnd())) {
          E.replace({}, "");
          return std::nullopt;
        }
        Text = S.text(CharSourceRange::getCharRange(Parens.getBegin().getLocWithOffset(1), Parens.getEnd()));
      }
      E.replaceTokens(NE->getSourceRange(), "std::make_unique<" + *Spelled + ">(" + Text + ")");
    }
    cxxr::ptr::eraseStatement(S, E, Delete);
    return std::nullopt;
  }
};

void run(cxxr::Session &S) {
  Heap H(S);
  H.TraverseDecl(S.Ctx.getTranslationUnitDecl());
}

const cxxr::RegisterPass Reg("heap", "locals owning one new -> std::unique_ptr / std::vector", run);

} // namespace
