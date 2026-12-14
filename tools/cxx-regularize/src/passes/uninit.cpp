// Pass uninit: a local variable declared without an initializer, which
// C++ leaves indeterminate, is value-initialized (docs/cxx-passes.md).
//
//   int n;        ->  int n = 0;
//   bool found;   ->  bool found = false;
//   Node *p;      ->  Node *p = nullptr;
//   int a[4];     ->  int a[4]{};
//   Point q;      ->  Point q{};
//
// Proof. In C++23 an evaluation that produces an indeterminate value has
// undefined behaviour ([basic.indet]), except for unsigned ordinary
// character types and std::byte, whose indeterminate values may be copied.
// So on every execution without undefined behaviour each scalar part of
// the variable is written before it is read, and its initial value is
// never observed: giving it one changes no defined execution. The
// variables are those of automatic storage of scalar type, arrays of them,
// and classes whose default constructor is trivial (default-initializing
// those leaves every member indeterminate, and `{}` zero-initializes them
// instead). Refused with a finding:
// - unsigned char, std::byte (and char8_t) anywhere in the type: their
//   indeterminate values can be copied without undefined behaviour;
// - volatile variables: the initialization would be an extra access;
// - variable-length arrays, which cannot be initialized;
// - declarations a jump may bypass: jumping past a declaration with an
//   initializer is ill-formed ([stmt.dcl]), so a case/default label after
//   the declaration in its block, of a switch that begins before it, or a
//   goto anywhere in the function, keeps the variable as it is;
// - declarations written in a macro.
// Classes with a non-trivial default constructor are already initialized
// and are left alone without a finding.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"

#include "clang/AST/DeclCXX.h"
#include "clang/AST/ExprCXX.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/AST/StmtCXX.h"
#include "clang/AST/TypeLoc.h"

#include <set>

using namespace clang;

namespace {

// Whether the type holds an unsigned ordinary character or std::byte.
bool holdsByte(QualType T, const ASTContext &Ctx) {
  T = Ctx.getBaseElementType(T).getCanonicalType();
  if (const auto *B = T->getAs<BuiltinType>()) {
    return B->getKind() == BuiltinType::UChar || B->getKind() == BuiltinType::Char_U ||
           B->getKind() == BuiltinType::Char8;
  }
  if (const auto *ET = T->getAs<EnumType>()) {
    const EnumDecl *ED = ET->getDecl();
    return ED->isInStdNamespace() && ED->getName() == "byte";
  }
  if (const auto *RD = T->getAsCXXRecordDecl()) {
    for (const CXXBaseSpecifier &B : RD->bases()) {
      if (holdsByte(B.getType(), Ctx)) {
        return true;
      }
    }
    for (const FieldDecl *F : RD->fields()) {
      if (holdsByte(F->getType(), Ctx)) {
        return true;
      }
    }
  }
  return false;
}

// Statements of the kinds a jump lands on or jumps with.
void collectJumps(const Stmt *S, std::vector<const Stmt *> &Labels, bool &Goto) {
  if (S == nullptr) {
    return;
  }
  if (isa<LabelStmt>(S) || isa<SwitchCase>(S)) {
    Labels.push_back(S);
  }
  if (isa<GotoStmt>(S) || isa<IndirectGotoStmt>(S)) {
    Goto = true;
  }
  for (const Stmt *C : S->children()) {
    collectJumps(C, Labels, Goto);
  }
}

class UninitVisitor : public RecursiveASTVisitor<UninitVisitor> {
public:
  explicit UninitVisitor(cxxr::Session &S) : S(S) {}

  bool VisitDeclStmt(DeclStmt *DS) {
    for (Decl *D : DS->decls()) {
      if (auto *VD = dyn_cast<VarDecl>(D)) {
        check(VD, DS);
      }
    }
    return true;
  }

private:
  cxxr::Session &S;

  // The variable is left indeterminate by its declaration.
  static bool indeterminate(const VarDecl *VD) {
    const Expr *Init = VD->getInit();
    if (Init == nullptr) {
      return true;
    }
    const auto *CE = dyn_cast<CXXConstructExpr>(Init);
    // `P p;` is a call-style init with no parentheses written.
    return CE != nullptr && VD->getInitStyle() == VarDecl::CallInit &&
           CE->getParenOrBraceRange().isInvalid() && CE->getNumArgs() == 0 &&
           CE->getConstructor()->isDefaultConstructor() && CE->getConstructor()->isTrivial();
  }

  // The variable's type is one default-initialization leaves indeterminate.
  [[nodiscard]] bool handledType(QualType T) const {
    const QualType E = S.Ctx.getBaseElementType(T);
    if (E->isScalarType()) {
      return true;
    }
    const auto *RD = E->getAsCXXRecordDecl();
    return RD != nullptr && RD->hasDefinition() && RD->hasTrivialDefaultConstructor() && !RD->isLambda();
  }

  [[nodiscard]] std::string initializer(QualType T) const {
    const QualType C = T.getCanonicalType();
    if (C->isBooleanType()) {
      return " = false";
    }
    if (C->isBuiltinType() && C->isIntegerType()) {
      return " = 0";
    }
    if (C->isPointerType() || C->isMemberPointerType() || C->isNullPtrType()) {
      return " = nullptr";
    }
    return "{}";
  }

  // A jump may bypass the declaration: a goto anywhere in the function
  // (labels are reached only by gotos), or a case label after it in its
  // block whose switch begins before it.
  [[nodiscard]] std::string bypassed(const DeclStmt *DS) const {
    const FunctionDecl *FD = S.enclosingFunction(DS);
    if (FD == nullptr || FD->getBody() == nullptr) {
      return "no enclosing function";
    }
    std::vector<const Stmt *> Labels;
    bool Goto = false;
    collectJumps(FD->getBody(), Labels, Goto);
    if (Goto) {
      return "the function contains a goto, which may jump past the initialization";
    }
    const Stmt *Block = S.parentStmt(DS);
    while (Block != nullptr && !isa<CompoundStmt>(Block)) {
      Block = S.parentStmt(Block);
    }
    if (Block == nullptr) {
      return "";
    }
    const SourceManager &SM = S.SM;
    const SourceLocation Begin = SM.getExpansionLoc(DS->getBeginLoc());
    const SourceLocation After = SM.getExpansionLoc(DS->getEndLoc());
    const SourceLocation BlockEnd = SM.getExpansionLoc(Block->getEndLoc());
    for (const Stmt *L : Labels) {
      const SourceLocation Loc = SM.getExpansionLoc(L->getBeginLoc());
      if (!isa<SwitchCase>(L) || !SM.isBeforeInTranslationUnit(After, Loc) ||
          !SM.isBeforeInTranslationUnit(Loc, BlockEnd)) {
        continue;
      }
      const Stmt *Sw = S.parentStmt(L);
      while (Sw != nullptr && !isa<SwitchStmt>(Sw)) {
        Sw = S.parentStmt(Sw);
      }
      if (Sw == nullptr || SM.isBeforeInTranslationUnit(SM.getExpansionLoc(Sw->getBeginLoc()), Begin)) {
        return "a case label after it may jump past the initialization";
      }
    }
    return "";
  }

  void check(const VarDecl *VD, const DeclStmt *DS) {
    if (!S.inMainFile(VD) || !VD->hasLocalStorage() || isa<ParmVarDecl>(VD) || isa<DecompositionDecl>(VD) ||
        VD->isInitCapture() || VD->isCXXForRangeDecl() || VD->isExceptionVariable() ||
        VD->getType()->isDependentType() || VD->getType()->isReferenceType() || !indeterminate(VD)) {
      return;
    }
    const QualType T = VD->getType();
    if (!handledType(T)) {
      return;
    }
    const std::string Name = "'" + VD->getNameAsString() + "'";
    if (T.isVolatileQualified() || S.Ctx.getBaseElementType(T).isVolatileQualified()) {
      S.finding(VD->getLocation(), Name + " left uninitialized: it is volatile");
      return;
    }
    if (T->isVariableArrayType()) {
      S.finding(VD->getLocation(),
                Name + " left uninitialized: a variable-length array cannot be initialized");
      return;
    }
    if (holdsByte(T, S.Ctx)) {
      S.finding(VD->getLocation(),
                Name + " left uninitialized: unsigned char and std::byte values may be copied indeterminate");
      return;
    }
    if (const std::string Why = bypassed(DS); !Why.empty()) {
      S.finding(VD->getLocation(), Name + " left uninitialized: " + Why);
      return;
    }
    SourceLocation End = VD->getLocation();
    if (const TypeSourceInfo *TSI = VD->getTypeSourceInfo()) {
      const SourceLocation TE = TSI->getTypeLoc().getEndLoc();
      if (TE.isValid() && S.SM.isBeforeInTranslationUnit(End, TE)) {
        End = TE;
      }
    }
    if (!S.inMainFile(End) || !S.inMainFile(DS->getBeginLoc()) || !S.inMainFile(DS->getEndLoc())) {
      S.finding(VD->getLocation(), Name + " left uninitialized: declared inside a macro expansion");
      return;
    }
    if (!S.insertAfterToken(End, initializer(T))) {
      S.finding(VD->getLocation(), Name + " left uninitialized: the edit overlaps another edit");
    }
  }
};

void run(cxxr::Session &S) {
  UninitVisitor V(S);
  V.TraverseDecl(S.Ctx.getTranslationUnitDecl());
}

const cxxr::RegisterPass Reg("uninit", "uninitialized locals -> value-initialized", run);

} // namespace
