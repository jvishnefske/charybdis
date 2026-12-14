// Pass arrays: a C array `T a[N]` becomes `std::array<T, N> a`
// (docs/cxx-passes.md).
//
//   int squares[4] = {0, 1, 4, 9};          std::array<std::int32_t, 4> squares = {0, 1, 4, 9};
//   Point path[] = {{0, 0}, {1, 2}};   ->   std::array<Point, 2> path = {{{0, 0}, {1, 2}}};
//   struct Buf { char data[16]; };          struct Buf { std::array<char, 16> data; };
//
// The proof. A local, global or static array variable, or a field of a
// struct or class (not a union), with a constant bound N > 0 and an element
// type that is neither an array nor volatile, is rewritten only when every
// use of it is one of:
// - a subscript `a[i]` (the array decays to a pointer that is subscripted);
//   under `&` only with a constant index in [0, N);
// - the range of a range-based for;
// - the operand of sizeof or alignof;
// - the argument of a std::span constructor with dynamic extent and the
//   same element type (after the span pass: a span parameter);
// - the argument of std::size / std::ssize.
// std::array<T, N> holds exactly one member, `T _M_elems[N]` in libstdc++,
// so it has the size and alignment of T[N], and its elements are the same
// objects in the same order with the same lifetime (constructed in order,
// destroyed in reverse). `a[i]` is std::array::operator[], which returns the
// same element for 0 <= i < N and, with the runtime's standard library
// hardening (docs/bijection.md 6.2), aborts otherwise, exactly where the C
// subscript was undefined (a negative index converts to a huge size_t);
// `&a[i]` for a constant i in range is the address of the same element.
// A range-for iterates the same elements in the same order; sizeof gives the
// same value; std::size gives N; a span built from a std::array<T, N>& has
// the data pointer and size of the one built from T(&)[N].
// Initialisation is the same: std::array is an aggregate whose only member
// is the C array, so `std::array<T, N> a = {L}` initialises that member
// from the braced list L exactly as `T a[N] = L` did. When L holds only
// expressions, brace elision gives the same meaning to `= L`, which is kept
// as written; when L holds a nested braced list (an array of structs), the
// pass writes the extra braces. The same goes for a field's default member
// initializer, its mem-initializers, and explicit braced sub-lists for it in
// aggregate initialisation of its class. No initializer means default
// initialisation of the same elements; `T a[] = {..}` gets N from the type.
//
// Refused, with a finding [RW-CXX-ARRAYS]: any other use (a decay to a
// pointer passed to a T* parameter, arithmetic, comparison, assignment to a
// pointer), a string-literal or designated initializer, a
// multi-dimensional array, an extern array, a global with external linkage
// outside a whole program, a field of a union or of a class that is
// decomposed by a structured binding, an array captured by a lambda, and
// declarations the tool cannot rewrite exactly (several declarators in one
// declaration, a typedef'd array type, an attribute, a macro).
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"
#include "pointers.hpp"

#include "clang/AST/ExprCXX.h"
#include "clang/AST/ParentMapContext.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/AST/TypeLoc.h"
#include "clang/Lex/Lexer.h"

#include <map>
#include <optional>
#include <set>
#include <string>
#include <vector>

using namespace clang;

namespace {

std::string lineOf(const cxxr::Session &S, SourceLocation L) {
  return std::to_string(S.SM.getPresumedLoc(S.SM.getExpansionLoc(L)).getLine());
}

bool sameElement(QualType A, QualType B) {
  return A.getCanonicalType().getUnqualifiedType() == B.getCanonicalType().getUnqualifiedType();
}

// Every use of every array variable and field, and the context the checks
// need.
class Index : public RecursiveASTVisitor<Index> {
public:
  explicit Index(const cxxr::Session &S) : S(S) { TraverseDecl(S.Ctx.getTranslationUnitDecl()); }

  std::vector<const DeclaratorDecl *> Arrays;
  std::map<const Decl *, std::vector<const Expr *>> Uses;
  std::set<const Expr *> RangeInits;
  std::vector<const InitListExpr *> RecordInits;
  std::set<const RecordDecl *> Decomposed;

  bool VisitVarDecl(VarDecl *VD) {
    if (const auto *DD = dyn_cast<DecompositionDecl>(VD)) {
      if (const RecordDecl *RD = DD->getType()->getAsRecordDecl()) {
        Decomposed.insert(RD);
      }
      return true;
    }
    if (!isa<ParmVarDecl>(VD) && VD->getType()->isArrayType() && S.inMainFile(VD->getLocation())) {
      Arrays.push_back(VD);
    }
    return true;
  }

  bool VisitFieldDecl(FieldDecl *FD) {
    if (FD->getType()->isArrayType() && S.inMainFile(FD->getLocation())) {
      Arrays.push_back(FD);
    }
    return true;
  }

  bool VisitDeclRefExpr(DeclRefExpr *E) {
    Uses[E->getDecl()].push_back(E);
    return true;
  }

  bool VisitMemberExpr(MemberExpr *E) {
    Uses[E->getMemberDecl()].push_back(E);
    return true;
  }

  bool VisitCXXForRangeStmt(CXXForRangeStmt *FR) {
    if (const Expr *R = FR->getRangeInit()) {
      RangeInits.insert(R->IgnoreParens());
    }
    return true;
  }

  bool VisitInitListExpr(InitListExpr *ILE) {
    const InitListExpr *Sem = ILE->isSemanticForm() ? ILE : ILE->getSemanticForm();
    if (Sem != nullptr && Sem->getType()->isRecordType() && Seen.insert(Sem).second) {
      RecordInits.push_back(Sem);
    }
    return true;
  }

private:
  const cxxr::Session &S;
  std::set<const InitListExpr *> Seen;
};

class Arrays {
public:
  explicit Arrays(cxxr::Session &S) : S(S), Idx(S) {}

  void run() {
    for (const DeclaratorDecl *D : Idx.Arrays) {
      cxxr::ptr::Edits E(S);
      if (const std::optional<std::string> Why = rewrite(D, E)) {
        S.finding(D->getLocation(), "C array '" + D->getNameAsString() + "' kept: " + *Why);
        continue;
      }
      if (!E.ok()) {
        S.finding(D->getLocation(), "C array '" + D->getNameAsString() +
                                        "' kept: part of the rewrite is inside a macro expansion");
      } else if (!E.apply()) {
        S.finding(D->getLocation(),
                  "C array '" + D->getNameAsString() + "' kept: the edit overlaps another edit");
      } else {
        S.ensureRuntime();
      }
    }
  }

private:
  cxxr::Session &S;
  Index Idx;

  std::optional<std::string> rewrite(const DeclaratorDecl *D, cxxr::ptr::Edits &E) {
    const ConstantArrayType *AT = S.Ctx.getAsConstantArrayType(D->getType());
    if (AT == nullptr || D->getType()->isDependentType() || D->getDeclContext()->isDependentContext()) {
      return std::string("its bound is not a constant");
    }
    const QualType Elem = AT->getElementType();
    if (Elem->isArrayType()) {
      return std::string("it is multi-dimensional");
    }
    if (Elem.isVolatileQualified()) {
      return std::string("its elements are volatile");
    }
    if (AT->getSize().isZero()) {
      return std::string("it has no elements");
    }
    const auto *VD = dyn_cast<VarDecl>(D);
    const auto *FD = dyn_cast<FieldDecl>(D);
    if (VD != nullptr) {
      if (VD->hasExternalStorage() || VD->isStaticDataMember()) {
        return std::string("it is extern or a static member");
      }
      if (VD->getPreviousDecl() != nullptr || VD->getMostRecentDecl() != VD) {
        return std::string("it is declared more than once");
      }
      if (VD->hasGlobalStorage() && !VD->isStaticLocal() && VD->isExternallyVisible() &&
          !S.Opts.WholeProgram) {
        return std::string("it has external linkage and the translation unit is not the whole program");
      }
    } else if (FD != nullptr) {
      const RecordDecl *RD = FD->getParent();
      if (RD->isUnion()) {
        return std::string("it is a member of a union");
      }
      if (Idx.Decomposed.contains(RD)) {
        return std::string("its class is decomposed by a structured binding");
      }
    } else {
      return std::string("it is not a variable or a field");
    }
    // Every use.
    const auto It = Idx.Uses.find(D);
    if (It != Idx.Uses.end()) {
      for (const Expr *U : It->second) {
        if (std::optional<std::string> Why = use(U, AT)) {
          return *Why + " at line " + lineOf(S, U->getExprLoc());
        }
      }
    }
    // The declaration.
    if (std::optional<std::string> Why = declaration(D, VD, AT, E)) {
      return Why;
    }
    // Initializers.
    if (VD != nullptr) {
      return init(VD->getInit(), E);
    }
    if (std::optional<std::string> Why = init(FD->getInClassInitializer(), E)) {
      return Why;
    }
    return fieldInits(FD, E);
  }

  std::optional<std::string> use(const Expr *U, const ConstantArrayType *AT) const {
    if (const auto *Ref = dyn_cast<DeclRefExpr>(U);
        Ref != nullptr && Ref->refersToEnclosingVariableOrCapture()) {
      return std::string("it is captured by a lambda");
    }
    if (Idx.RangeInits.contains(U)) {
      return std::nullopt;
    }
    const Stmt *Child = nullptr;
    const Stmt *P = cxxr::ptr::parentSkippingParens(S, U, Child);
    if (P == nullptr) {
      return std::string("it is used outside an expression");
    }
    if (const auto *UE = dyn_cast<UnaryExprOrTypeTraitExpr>(P)) {
      if (UE->getKind() == UETT_SizeOf || UE->getKind() == UETT_AlignOf) {
        return std::nullopt;
      }
      return std::string("it is the operand of a type trait");
    }
    if (const auto *ICE = dyn_cast<ImplicitCastExpr>(P);
        ICE != nullptr && ICE->getCastKind() == CK_ArrayToPointerDecay) {
      const auto *ASE = dyn_cast_or_null<ArraySubscriptExpr>(cxxr::ptr::parentSkippingParens(S, ICE, Child));
      if (ASE == nullptr || ASE->getLHS() != Child) {
        return std::string("it decays to a pointer");
      }
      const Stmt *Below = nullptr;
      const auto *UO = dyn_cast_or_null<UnaryOperator>(cxxr::ptr::parentSkippingParens(S, ASE, Below));
      if (UO != nullptr && UO->getOpcode() == UO_AddrOf) {
        Expr::EvalResult R;
        if (!ASE->getIdx()->EvaluateAsInt(R, S.Ctx) || R.Val.getInt().isNegative() ||
            R.Val.getInt().getZExtValue() >= AT->getSize().getZExtValue()) {
          return std::string("the address of an element is taken with an index that may be out of bounds");
        }
      }
      return std::nullopt;
    }
    while (const auto *ICE = dyn_cast<ImplicitCastExpr>(P)) {
      if (ICE->getCastKind() != CK_NoOp) {
        break;
      }
      P = cxxr::ptr::parentSkippingParens(S, ICE, Child);
    }
    if (const auto *CE = dyn_cast_or_null<CXXConstructExpr>(P); CE != nullptr && CE->getNumArgs() == 1) {
      const auto *Spec =
          dyn_cast_or_null<ClassTemplateSpecializationDecl>(CE->getType()->getAsCXXRecordDecl());
      if (Spec != nullptr && Spec->isInStdNamespace() && Spec->getName() == "span") {
        const TemplateArgumentList &Args = Spec->getTemplateArgs();
        if (Args.size() == 2 && Args[0].getKind() == TemplateArgument::Type &&
            sameElement(Args[0].getAsType(), AT->getElementType()) &&
            Args[1].getKind() == TemplateArgument::Integral && Args[1].getAsIntegral().isMaxValue()) {
          return std::nullopt;
        }
      }
      return std::string("it initializes an object that is not a std::span of its elements");
    }
    if (const auto *CE = dyn_cast_or_null<CallExpr>(P)) {
      const FunctionDecl *F = CE->getDirectCallee();
      if (F != nullptr && F->isInStdNamespace() && F->getDeclName().isIdentifier() &&
          (F->getName() == "size" || F->getName() == "ssize") && CE->getNumArgs() == 1) {
        return std::nullopt;
      }
      return std::string("it is passed by reference as a C array");
    }
    return std::string("it is used as a C array");
  }

  std::optional<std::string> declaration(const DeclaratorDecl *D, const VarDecl *VD,
                                         const ConstantArrayType *AT, cxxr::ptr::Edits &E) const {
    // One declarator per declaration.
    if (VD != nullptr && VD->isLocalVarDecl()) {
      const auto Parents = S.Ctx.getParents(*VD);
      const auto *DS = Parents.empty() ? nullptr : Parents[0].get<DeclStmt>();
      if (DS == nullptr || !DS->isSingleDecl()) {
        return std::string("it shares its declaration with other names");
      }
    } else {
      for (const Decl *Other : D->getDeclContext()->decls()) {
        if (Other != D && Other->getBeginLoc() == D->getBeginLoc()) {
          return std::string("it shares its declaration with other names");
        }
      }
    }
    const TypeSourceInfo *TSI = D->getTypeSourceInfo();
    const auto ATL = TSI == nullptr ? ArrayTypeLoc() : TSI->getTypeLoc().getAs<ArrayTypeLoc>();
    if (ATL.isNull() || !ATL.getElementLoc().getAs<ArrayTypeLoc>().isNull()) {
      return std::string("its type is not written as 'T name[N]'");
    }
    const SourceLocation Start = cxxr::ptr::typeStart(S, D);
    if (Start.isInvalid()) {
      return std::string("its declaration has specifiers the tool does not rewrite");
    }
    const QualType Elem = AT->getElementType();
    const std::optional<std::string> Spelled = cxxr::spellType(Elem.getUnqualifiedType(), S.Ctx);
    if (!Spelled || !cxxr::ptr::usableSpelling(*Spelled)) {
      return std::string("its element type has no spelling the tool trusts");
    }
    std::string Bound;
    if (const Expr *Size = ATL.getSizeExpr()) {
      const Expr *Bare = Size->IgnoreParenImpCasts();
      if (isa<IntegerLiteral>(Bare) || isa<DeclRefExpr>(Bare)) {
        Bound = S.text(Bare);
      }
    }
    if (Bound.empty()) {
      Bound = std::to_string(AT->getSize().getZExtValue());
    }
    const bool Const = Elem.isConstQualified() && (VD == nullptr || !VD->isConstexpr());
    const std::string Type =
        std::string(Const ? "const " : "") + "std::array<" + *Spelled + ", " + Bound + ">";
    E.replace(CharSourceRange::getCharRange(Start, D->getLocation()), Type + " ");
    E.replaceTokens(ATL.getBracketsRange(), "");
    return std::nullopt;
  }

  // An initializer of the array: kept, or wrapped in one more pair of braces
  // when it holds a nested braced list.
  std::optional<std::string> init(const Expr *Init, cxxr::ptr::Edits &E) const {
    if (Init == nullptr) {
      return std::nullopt;
    }
    Init = Init->IgnoreImplicit();
    // No written initializer (default construction of class elements) or
    // value initialisation: std::array does the same to each element.
    if (const auto *CE = dyn_cast<CXXConstructExpr>(Init); CE != nullptr && CE->getNumArgs() == 0) {
      return std::nullopt;
    }
    if (isa<ImplicitValueInitExpr>(Init)) {
      return std::nullopt;
    }
    const auto *ILE = dyn_cast<InitListExpr>(Init);
    if (ILE == nullptr) {
      return std::string(isa<StringLiteral>(Init) ? "it is initialized from a string literal"
                                                  : "its initializer is not a braced list");
    }
    return braced(ILE, E);
  }

  std::optional<std::string> braced(const InitListExpr *ILE, cxxr::ptr::Edits &E) const {
    const InitListExpr *Syn = ILE->isSyntacticForm() ? ILE : ILE->getSyntacticForm();
    if (Syn == nullptr) {
      Syn = ILE;
    }
    if (ILE->isStringLiteralInit()) {
      return std::string("it is initialized from a string literal");
    }
    bool Nested = false;
    for (const Stmt *C : Syn->children()) {
      if (isa<DesignatedInitExpr>(C)) {
        return std::string("its initializer has designators");
      }
      Nested = Nested || isa<InitListExpr>(C);
    }
    if (Nested) {
      const SourceLocation L = Syn->getLBraceLoc();
      const SourceLocation R = Syn->getRBraceLoc();
      if (L.isInvalid() || R.isInvalid()) {
        return std::string("its initializer is not written with braces");
      }
      const SourceLocation AfterL = L.getLocWithOffset(1);
      E.replace(CharSourceRange::getCharRange(AfterL, AfterL), "{");
      E.replace(CharSourceRange::getCharRange(R, R), "}");
    }
    return std::nullopt;
  }

  // The initializers of a field outside its declaration: mem-initializers of
  // the constructors, and braced sub-lists in aggregate initialisation.
  std::optional<std::string> fieldInits(const FieldDecl *FD, cxxr::ptr::Edits &E) const {
    const RecordDecl *RD = FD->getParent();
    if (const auto *CRD = dyn_cast<CXXRecordDecl>(RD)) {
      for (const CXXConstructorDecl *Ctor : CRD->ctors()) {
        for (const CXXCtorInitializer *CI : Ctor->inits()) {
          if (CI->getMember() != FD || !CI->isWritten()) {
            continue;
          }
          if (std::optional<std::string> Why = init(CI->getInit(), E)) {
            return Why;
          }
        }
      }
    }
    for (const InitListExpr *Sem : Idx.RecordInits) {
      if (Sem->getType()->getAsRecordDecl() != RD) {
        continue;
      }
      // The semantic list initialises the bases first, then the fields.
      const auto *CRD = dyn_cast<CXXRecordDecl>(RD);
      const unsigned I = FD->getFieldIndex() + (CRD != nullptr ? CRD->getNumBases() : 0);
      if (I >= Sem->getNumInits()) {
        continue;
      }
      const Expr *Init = Sem->getInit(I)->IgnoreImplicit();
      if (isa<StringLiteral>(Init)) {
        return std::string("it is initialized from a string literal");
      }
      const auto *Sub = dyn_cast<InitListExpr>(Init);
      if (Sub == nullptr || Sub->getLBraceLoc().isInvalid()) {
        // Brace elision: the elements come from the enclosing list, which
        // std::array takes the same way.
        continue;
      }
      if (std::optional<std::string> Why = braced(Sub, E)) {
        return Why;
      }
    }
    return std::nullopt;
  }
};

void run(cxxr::Session &S) { Arrays(S).run(); }

const cxxr::RegisterPass Reg("arrays", "C arrays -> std::array", run);

} // namespace
