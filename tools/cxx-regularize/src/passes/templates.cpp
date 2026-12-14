// Pass templates: a type parameter of a function template that the program
// only ever instantiates with integer types is constrained to cb::Integer,
// the image of a Rust `T: cb::Integer` generic (docs/bijection.md section
// 4.4). Function templates stay templates: a generic lambda has no image
// (Rust closures cannot be generic).
//
//   template <typename T> T clamp(T v, T lo, T hi);  clamp(5, 0, 3); clamp(9L, 0L, 4L);
//   ->
//   template <cb::Integer T> T clamp(T v, T lo, T hi);
//
// Why the program is the same program:
//
// * Every specialization of the template in the translation unit
//   (FunctionTemplateDecl::specializations(): implicit instantiations,
//   explicit instantiations and the declarations deduction produced for
//   candidates that lost overload resolution) has an integer type
//   satisfying cb::Integer for the parameter. Every call, address-of and
//   overload candidate of the program deduced such a T, so the constrained
//   template is viable for each of them exactly when the unconstrained one
//   was, with the same deduced arguments and the same body.
// * Constraints decide between candidates only when two function templates
//   are otherwise equally good (more constrained wins). The pass refuses a
//   template when another function template of the same name exists in
//   the translation unit, and when it has explicit specializations; a
//   non-template function of the same name beats or loses to the template
//   regardless of its constraints.
// * Nothing else sees the constraint: the pass refuses templates whose body
//   prints its own signature (__PRETTY_FUNCTION__, std::source_location),
//   and requires every redeclaration in the main file (they must all carry
//   the same constraint) and whole-program knowledge or internal linkage
//   (the constraint is part of the mangled name of each specialization,
//   which an explicit instantiation in another translation unit provides).
//
// Out of scope (refused with a finding): member function templates, class
// templates, abbreviated parameters (`auto`), parameter packs. The bodies
// are not touched: arithmetic on T is dependent, and the arith pass does not
// rewrite it (with T = std::int8_t, `a + b` promotes to int where cb::add
// would not).
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"

#include "clang/AST/DeclCXX.h"
#include "clang/AST/DeclTemplate.h"
#include "clang/AST/ExprCXX.h"
#include "clang/AST/ExprConcepts.h"
#include "clang/AST/ParentMapContext.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/Lex/Lexer.h"

#include <algorithm>
#include <map>
#include <set>

using namespace clang;

namespace {

class Collector : public RecursiveASTVisitor<Collector> {
public:
  std::vector<const FunctionTemplateDecl *> Functions;
  std::vector<const ClassTemplateDecl *> Classes;
  std::map<const IdentifierInfo *, std::set<const Decl *>> ByName;
  std::vector<const UnresolvedLookupExpr *> Lookups;
  std::vector<const LambdaExpr *> GenericLambdas;

  bool VisitFunctionTemplateDecl(FunctionTemplateDecl *D) {
    // Member templates compete only inside their class, where a free
    // template is hidden by them anyway.
    if (const IdentifierInfo *II = D->getIdentifier();
        II != nullptr && D->getDeclContext()->getRedeclContext()->isFileContext()) {
      ByName[II].insert(D->getCanonicalDecl());
    }
    if (D->isCanonicalDecl()) {
      Functions.push_back(D);
    }
    return true;
  }

  bool VisitUnresolvedLookupExpr(UnresolvedLookupExpr *E) {
    Lookups.push_back(E);
    return true;
  }

  // A lambda's class is implicit code, not visited as a declaration.
  bool VisitLambdaExpr(LambdaExpr *E) {
    if (E->isGenericLambda()) {
      GenericLambdas.push_back(E);
    }
    return true;
  }

  bool VisitClassTemplateDecl(ClassTemplateDecl *D) {
    if (D->isCanonicalDecl()) {
      Classes.push_back(D);
    }
    return true;
  }
};

// The integer types of cb::Integer (runtime/charybdis.hpp): integral, not
// bool, not a character type.
bool isInteger(QualType T) {
  const auto *B = dyn_cast<BuiltinType>(T.getCanonicalType().getUnqualifiedType());
  if (B == nullptr) {
    return false;
  }
  switch (B->getKind()) {
  case BuiltinType::SChar:
  case BuiltinType::UChar:
  case BuiltinType::Short:
  case BuiltinType::UShort:
  case BuiltinType::Int:
  case BuiltinType::UInt:
  case BuiltinType::Long:
  case BuiltinType::ULong:
  case BuiltinType::LongLong:
  case BuiltinType::ULongLong:
    return true;
  default:
    return false;
  }
}

bool namesItself(const Stmt *S) {
  if (S == nullptr) {
    return false;
  }
  if (isa<PredefinedExpr, SourceLocExpr>(S)) {
    return true;
  }
  if (const auto *D = dyn_cast<CXXDefaultArgExpr>(S); D != nullptr && namesItself(D->getExpr())) {
    return true;
  }
  if (const auto *D = dyn_cast<CXXDefaultInitExpr>(S); D != nullptr && namesItself(D->getExpr())) {
    return true;
  }
  return std::ranges::any_of(S->children(), [](const Stmt *C) { return namesItself(C); });
}

// The unconstrained type parameters written `typename T` / `class T`.
std::vector<unsigned> candidates(const TemplateParameterList *TPL) {
  std::vector<unsigned> Out;
  for (unsigned I = 0; I < TPL->size(); ++I) {
    const auto *TTP = dyn_cast<TemplateTypeParmDecl>(TPL->getParam(I));
    if (TTP != nullptr && !TTP->hasTypeConstraint() && !TTP->isParameterPack() && !TTP->isImplicit()) {
      Out.push_back(I);
    }
  }
  return Out;
}

class TemplatesPass {
public:
  TemplatesPass(cxxr::Session &S, const Collector &C) : S(S), C(C) {}

  void run() {
    for (const ClassTemplateDecl *D : C.Classes) {
      if (S.inMainFile(D) && !candidates(D->getTemplateParameters()).empty()) {
        S.finding(D->getLocation(), "class template '" + D->getNameAsString() +
                                        "' kept unconstrained: class templates are out of scope");
      }
    }
    for (const LambdaExpr *E : C.GenericLambdas) {
      if (S.inMainFile(E->getBeginLoc())) {
        S.finding(E->getBeginLoc(), "generic lambda kept: it has no image (Rust closures cannot be generic)");
      }
    }
    for (const FunctionTemplateDecl *D : C.Functions) {
      if (S.inMainFile(D)) {
        function(D);
      }
    }
  }

private:
  cxxr::Session &S;
  const Collector &C;

  // The expression is evaluated in a function body, outside any
  // requires-expression: a call there that does not resolve is an error,
  // never a substitution failure, so a candidate that lost overload
  // resolution (which leaves no specialization) cannot have made it
  // ambiguous.
  [[nodiscard]] bool inBody(const Expr *E) const {
    DynTypedNodeList Parents = S.Ctx.getParents(*E);
    DynTypedNode Child = DynTypedNode::create(*E);
    while (!Parents.empty()) {
      const DynTypedNode P = Parents[0];
      if (P.get<RequiresExpr>() != nullptr) {
        return false;
      }
      if (const auto *FD = P.get<FunctionDecl>()) {
        const Stmt *Body = FD->getBody();
        return Body != nullptr && Child.get<Stmt>() == Body;
      }
      if (P.get<Decl>() != nullptr) {
        return false;
      }
      Child = P;
      Parents = S.Ctx.getParents(P);
    }
    return false;
  }

  // Constrains what it can; false when the whole template is refused or
  // out of scope.
  bool function(const FunctionTemplateDecl *D) {
    const TemplateParameterList *TPL = D->getTemplateParameters();
    const std::string Name = D->getNameAsString();
    auto Refuse = [&](const std::string &Why) {
      S.finding(D->getLocation(), "template '" + Name + "' kept unconstrained: " + Why);
      return false;
    };
    const auto *RD = dyn_cast<CXXRecordDecl>(D->getDeclContext());
    if (RD != nullptr && RD->isLambda()) {
      return false; // reported with the lambda expression
    }
    for (const NamedDecl *P : *TPL) {
      if (const auto *TTP = dyn_cast<TemplateTypeParmDecl>(P); TTP != nullptr && TTP->isImplicit()) {
        Refuse("an abbreviated parameter (auto) is out of scope");
        break;
      }
    }
    const std::vector<unsigned> Params = candidates(TPL);
    if (Params.empty()) {
      return false;
    }
    if (RD != nullptr) {
      return Refuse("member function templates are out of scope");
    }
    if (!D->getDeclContext()->getRedeclContext()->isFileContext()) {
      return Refuse("it is not declared at namespace scope");
    }
    for (const RedeclarableTemplateDecl *R : D->redecls()) {
      if (!S.inMainFile(R)) {
        return Refuse("it is also declared outside the main file");
      }
    }
    if (D->getTemplatedDecl()->isExternallyVisible() && !S.Opts.WholeProgram) {
      return Refuse("it has external linkage and other translation units may instantiate it");
    }
    if (const IdentifierInfo *II = D->getIdentifier()) {
      const auto It = C.ByName.find(II);
      if (It != C.ByName.end() && It->second.size() > 1) {
        return Refuse("another function template is named '" + Name + "'");
      }
    }
    const FunctionDecl *Def = D->getTemplatedDecl()->getDefinition();
    if (Def != nullptr && namesItself(Def->getBody())) {
      return Refuse("its body reads its own signature (__PRETTY_FUNCTION__ or std::source_location)");
    }
    for (const UnresolvedLookupExpr *E : C.Lookups) {
      for (const NamedDecl *ND : E->decls()) {
        const auto *T = dyn_cast<FunctionTemplateDecl>(ND->getUnderlyingDecl());
        if (T != nullptr && T->getCanonicalDecl() == D && !inBody(E)) {
          return Refuse(
              "a dependent call of it is tested in a requires-expression or a declaration, where an "
              "ambiguous call is false rather than an error");
        }
      }
    }
    bool Any = false;
    for (const FunctionDecl *Spec : D->specializations()) {
      Any = true;
      if (Spec->getTemplateSpecializationKind() == TSK_ExplicitSpecialization) {
        return Refuse("it has an explicit specialization");
      }
    }
    if (!Any) {
      return Refuse("it is never instantiated");
    }
    for (const unsigned I : Params) {
      const NamedDecl *P = TPL->getParam(I);
      std::optional<std::string> Bad;
      for (const FunctionDecl *Spec : D->specializations()) {
        const TemplateArgumentList *Args = Spec->getTemplateSpecializationArgs();
        if (Args == nullptr || I >= Args->size() || (*Args)[I].getKind() != TemplateArgument::Type) {
          Bad = "an unknown argument";
          break;
        }
        const QualType T = (*Args)[I].getAsType();
        if (!isInteger(T)) {
          Bad = "'" + T.getAsString(S.Ctx.getPrintingPolicy()) + "'";
          break;
        }
      }
      if (Bad) {
        S.finding(P->getLocation(), "parameter '" + P->getNameAsString() + "' of '" + Name +
                                        "' kept unconstrained: it is instantiated with " + *Bad +
                                        ", which is not a cb::Integer");
        continue;
      }
      constrain(D, I);
    }
    return true;
  }

  // Replaces `typename` / `class` of parameter I in every redeclaration.
  void constrain(const FunctionTemplateDecl *D, unsigned I) {
    std::vector<SourceLocation> Keywords;
    for (const RedeclarableTemplateDecl *R : D->redecls()) {
      const NamedDecl *P = R->getTemplateParameters()->getParam(I);
      const SourceLocation Loc = P->getBeginLoc();
      Token Tok;
      if (!S.inMainFile(Loc) || Lexer::getRawToken(Loc, Tok, S.SM, S.LO) || !Tok.is(tok::raw_identifier) ||
          (Tok.getRawIdentifier() != "typename" && Tok.getRawIdentifier() != "class")) {
        S.finding(P->getLocation(), "parameter '" + P->getNameAsString() + "' of '" + D->getNameAsString() +
                                        "' kept unconstrained: its declaration is written in a macro");
        return;
      }
      Keywords.push_back(Loc);
    }
    for (const SourceLocation Loc : Keywords) {
      S.replace(SourceRange(Loc, Loc), "cb::Integer");
    }
    S.ensureRuntime();
  }
};

void run(cxxr::Session &S) {
  Collector C;
  C.TraverseDecl(S.Ctx.getTranslationUnitDecl());
  TemplatesPass P(S, C);
  P.run();
}

const cxxr::RegisterPass Reg("templates", "integer-only type parameters of function templates -> cb::Integer",
                             run);

} // namespace
