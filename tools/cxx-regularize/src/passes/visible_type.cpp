// SPDX-License-Identifier: AGPL-3.0-or-later
#include "passes/visible_type.hpp"

#include "clang/AST/DeclCXX.h"
#include "clang/AST/DeclTemplate.h"
#include "clang/AST/RecursiveASTVisitor.h"

#include <cctype>

using namespace clang;

namespace cxxr {

namespace {

class Collector : public RecursiveASTVisitor<Collector> {
public:
  Collector(Session &S, std::map<std::string, std::vector<const NamedDecl *>> &Names,
            std::vector<const NamespaceDecl *> &Nominated)
      : S(S), Names(Names), Nominated(Nominated) {}

  bool VisitNamedDecl(NamedDecl *D) {
    if (D->isImplicit() || D->getIdentifier() == nullptr || !S.inMainFile(D)) {
      return true;
    }
    Names[D->getName().str()].push_back(D);
    return true;
  }

  bool VisitUsingDirectiveDecl(UsingDirectiveDecl *D) {
    if (S.inMainFile(D) || isa<TranslationUnitDecl>(D->getDeclContext())) {
      if (const NamespaceDecl *NS = D->getNominatedNamespace()) {
        Nominated.push_back(NS);
      }
    }
    return true;
  }

private:
  Session &S;
  std::map<std::string, std::vector<const NamedDecl *>> &Names;
  std::vector<const NamespaceDecl *> &Nominated;
};

// The records and enumerations a spelled type names.
void collectTags(QualType T, std::vector<const TagDecl *> &Out) {
  if (T.isNull()) {
    return;
  }
  if (const auto *PT = T->getAs<PointerType>()) {
    collectTags(PT->getPointeeType(), Out);
    return;
  }
  if (const auto *RT = T->getAs<ReferenceType>()) {
    collectTags(RT->getPointeeTypeAsWritten(), Out);
    return;
  }
  const TagDecl *D = T.getCanonicalType()->getAsTagDecl();
  if (D == nullptr) {
    return;
  }
  Out.push_back(D);
  if (const auto *Spec = dyn_cast<ClassTemplateSpecializationDecl>(D)) {
    for (const TemplateArgument &A : Spec->getTemplateArgs().asArray()) {
      if (A.getKind() == TemplateArgument::Type) {
        collectTags(A.getAsType(), Out);
      }
    }
  }
}

// The declaration the first name of D's spelling denotes: its outermost
// written enclosing namespace or class, or D itself.
const NamedDecl *leading(const TagDecl *D) {
  const NamedDecl *Outer = D;
  for (const DeclContext *DC = D->getDeclContext(); DC != nullptr; DC = DC->getParent()) {
    if (DC->isFunctionOrMethod() || isa<TranslationUnitDecl>(DC)) {
      break;
    }
    if (const auto *NS = dyn_cast<NamespaceDecl>(DC)) {
      if (NS->isAnonymousNamespace() || NS->isInline()) {
        continue;
      }
      Outer = NS;
    } else if (const auto *RD = dyn_cast<RecordDecl>(DC)) {
      Outer = RD;
    } else {
      // extern "C" blocks and the like are not written in a name.
      continue;
    }
  }
  return Outer;
}

bool isStdNamespace(const Decl *D) {
  const auto *NS = dyn_cast_or_null<NamespaceDecl>(D);
  return NS != nullptr && NS->getName() == "std" && isa<TranslationUnitDecl>(NS->getDeclContext());
}

// The identifiers of a spelling that are not preceded by `::`.
std::vector<std::string> leadingNames(const std::string &Sp) {
  static const std::set<std::string> Keywords = {"const", "volatile", "bool", "char", "float",  "double",
                                                 "void",  "short",    "int",  "long", "signed", "unsigned"};
  std::vector<std::string> Out;
  size_t I = 0;
  while (I < Sp.size()) {
    const auto C = static_cast<unsigned char>(Sp[I]);
    if (std::isalpha(C) == 0 && C != '_') {
      ++I;
      continue;
    }
    size_t J = I;
    while (J < Sp.size() && (std::isalnum(static_cast<unsigned char>(Sp[J])) != 0 || Sp[J] == '_')) {
      ++J;
    }
    const std::string Id = Sp.substr(I, J - I);
    size_t K = I;
    while (K > 0 && Sp[K - 1] == ' ') {
      --K;
    }
    const bool Qualified = K >= 2 && Sp[K - 1] == ':' && Sp[K - 2] == ':';
    if (!Qualified && !Keywords.contains(Id) && std::isdigit(static_cast<unsigned char>(Id[0])) == 0) {
      Out.push_back(Id);
    }
    I = J;
  }
  return Out;
}

} // namespace

TypeSpeller::TypeSpeller(Session &S) : S(S) {
  Collector C(S, Names, Nominated);
  C.TraverseDecl(S.Ctx.getTranslationUnitDecl());
}

bool TypeSpeller::sameEntity(const NamedDecl *D, const Decl *Want) const {
  if (Want == nullptr) {
    // The spelling names namespace std.
    return isStdNamespace(D);
  }
  if (isa<NamespaceDecl>(Want)) {
    return isa<NamespaceDecl>(D) && D->getCanonicalDecl() == Want->getCanonicalDecl();
  }
  if (const auto *TD = dyn_cast<TagDecl>(D)) {
    return TD->getCanonicalDecl() == Want->getCanonicalDecl();
  }
  if (const auto *TN = dyn_cast<TypedefNameDecl>(D)) {
    const TagDecl *Tag = TN->getUnderlyingType().getCanonicalType()->getAsTagDecl();
    return Tag != nullptr && Tag->getCanonicalDecl() == Want->getCanonicalDecl();
  }
  return false;
}

bool TypeSpeller::nameIsFree(const std::string &Name, const Decl *Want) const {
  if (const auto It = Names.find(Name); It != Names.end()) {
    for (const NamedDecl *D : It->second) {
      if (!sameEntity(D, Want)) {
        return false;
      }
    }
  }
  const IdentifierInfo &II = S.Ctx.Idents.get(Name);
  std::vector<const DeclContext *> Scopes;
  for (const NamespaceDecl *NS : Nominated) {
    Scopes.push_back(NS);
    for (const Decl *D : NS->decls()) {
      if (const auto *Inner = dyn_cast<NamespaceDecl>(D); Inner != nullptr && Inner->isInline()) {
        Scopes.push_back(Inner);
      }
    }
  }
  for (const DeclContext *DC : Scopes) {
    for (const NamedDecl *D : DC->lookup(DeclarationName(&II))) {
      if (!sameEntity(D, Want)) {
        return false;
      }
    }
  }
  return true;
}

bool TypeSpeller::usableAt(const TagDecl *D, SourceLocation Use, std::string &Why) const {
  const SourceManager &SM = S.SM;
  const SourceLocation U = SM.getExpansionLoc(Use);
  bool Before = false;
  for (const TagDecl *R : D->redecls()) {
    if (SM.isBeforeInTranslationUnit(SM.getExpansionLoc(R->getLocation()), U)) {
      Before = true;
    }
  }
  if (const auto *Spec = dyn_cast<ClassTemplateSpecializationDecl>(D)) {
    const SourceLocation T = SM.getExpansionLoc(Spec->getSpecializedTemplate()->getLocation());
    Before = Before || SM.isBeforeInTranslationUnit(T, U);
  }
  if (!Before) {
    Why = "'" + D->getNameAsString() + "' is not declared before this point";
    return false;
  }
  if (const auto *FD = dyn_cast<FunctionDecl>(D->getDeclContext())) {
    const SourceRange R = FD->getSourceRange();
    if (!SM.isBeforeInTranslationUnit(SM.getExpansionLoc(R.getBegin()), U) ||
        !SM.isBeforeInTranslationUnit(U, SM.getExpansionLoc(R.getEnd()))) {
      Why = "the local type '" + D->getNameAsString() + "' has no name here";
      return false;
    }
  } else if (D->getDeclContext()->isFunctionOrMethod()) {
    Why = "the local type '" + D->getNameAsString() + "' has no name here";
    return false;
  }
  for (const Decl *Cur = D; isa<RecordDecl>(Cur->getDeclContext());
       Cur = cast<RecordDecl>(Cur->getDeclContext())) {
    if (Cur->getAccess() == AS_private || Cur->getAccess() == AS_protected) {
      const SourceRange R = cast<RecordDecl>(Cur->getDeclContext())->getSourceRange();
      if (!SM.isBeforeInTranslationUnit(SM.getExpansionLoc(R.getBegin()), U) ||
          !SM.isBeforeInTranslationUnit(U, SM.getExpansionLoc(R.getEnd()))) {
        Why = "'" + D->getNameAsString() + "' is not accessible here";
        return false;
      }
    }
  }
  return true;
}

std::optional<std::string> TypeSpeller::spell(QualType T, SourceLocation Use, std::string &Why) const {
  std::optional<std::string> Sp = spellType(T, S.Ctx);
  if (!Sp || Sp->find('(') != std::string::npos) {
    Why = "the type '" + T.getAsString() + "' has no spelling in regular C++";
    return std::nullopt;
  }
  std::vector<const TagDecl *> Tags;
  collectTags(T, Tags);
  for (const TagDecl *D : Tags) {
    if (!usableAt(D, Use, Why)) {
      return std::nullopt;
    }
  }
  for (const std::string &Name : leadingNames(*Sp)) {
    const Decl *Want = nullptr;
    bool Found = Name == "std";
    for (const TagDecl *D : Tags) {
      const NamedDecl *L = leading(D);
      if (L->getName() == Name && !isStdNamespace(L)) {
        Want = L;
        Found = true;
      }
    }
    if (!Found) {
      Why = "the name '" + Name + "' in '" + *Sp + "' could not be checked";
      return std::nullopt;
    }
    if (!nameIsFree(Name, Want)) {
      Why = "the name '" + Name + "' means something else in this program";
      return std::nullopt;
    }
  }
  return Sp;
}

} // namespace cxxr
