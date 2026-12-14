// Pass auto: a written `auto` whose deduced type is known is replaced by
// that type's spelling (docs/cxx-passes.md).
//
//   auto n = v.size();         ->  std::size_t n = v.size();
//   for (const auto& e : v)    ->  for (const std::int32_t& e : v)
//   auto area(Rect r) { .. }   ->  std::int32_t area(Rect r) { .. }
//
// Proof. Only the `auto` token (with its type-constraint, if any) is
// replaced, by the spelling of the type deduction gave that placeholder.
// The declarator around it (`const`, `&`, `*`) is kept, so the declared
// entity has exactly the type it had: the program is the same program to
// the compiler. The spelling must denote that type at that point, which
// TypeSpeller (visible_type.hpp) checks: every named type is declared
// before and accessible, a local type is used inside its function, and no
// declaration gives a leading name another meaning. Textual substitution
// is not type substitution in three places, all refused:
// - a deduced reference (`auto&&` bound to an lvalue): `T& &&` does not
//   collapse when written;
// - a deduced pointer under a qualifier (`const auto p = &x` is
//   `int* const`, while `const int* p` is another type);
// - a deduced pointer shared by several declarators (`auto p = &a, q = &b`
//   would make q an int).
// Refused with a finding: structured bindings, decltype(auto), auto deduced
// as std::initializer_list, a dependent or undeduced auto (templates,
// generic lambdas), types without a spelling (iterators, function
// pointers, long long...). The closure type of a lambda is in the subset
// (`const auto f = [&](..) {..};`) and is left without a finding.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"
#include "passes/visible_type.hpp"

#include "clang/AST/DeclCXX.h"
#include "clang/AST/DeclTemplate.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/AST/TypeLoc.h"

#include <map>
#include <set>
#include <vector>

using namespace clang;

namespace {

// What the declarators written with one `auto` say about it. The type
// source info keeps the undeduced placeholder; the declared type holds the
// deduced one.
struct AutoUse {
  unsigned Declarators = 0;
  bool Qualified = false;
  const AutoType *Deduced = nullptr;
};

class AutoVisitor : public RecursiveASTVisitor<AutoVisitor> {
public:
  explicit AutoVisitor(cxxr::Session &S) : S(S) {}

  bool VisitDecompositionDecl(DecompositionDecl *D) {
    if (!S.inMainFile(D)) {
      return true;
    }
    if (const TypeSourceInfo *TSI = D->getTypeSourceInfo()) {
      for (TypeLoc L = TSI->getTypeLoc(); !L.isNull(); L = L.getNextTypeLoc()) {
        if (L.getAs<AutoTypeLoc>()) {
          Skip.insert(L.getBeginLoc());
        }
      }
    }
    S.finding(D->getLocation(), "structured binding kept: it has no spelled type");
    return true;
  }

  // `void f(auto x)` and `[](auto x)` invent a template parameter: the
  // function is a template, and the auto has no single type.
  bool VisitParmVarDecl(ParmVarDecl *D) {
    const TypeSourceInfo *TSI = D->getTypeSourceInfo();
    if (TSI != nullptr && D->getType()->getAs<TemplateTypeParmType>() != nullptr && S.inMainFile(D) &&
        llvm::StringRef(S.text(TSI->getTypeLoc().getSourceRange())).ends_with("auto")) {
      S.finding(D->getTypeSpecStartLoc(), "auto parameter kept: it makes the function a template");
    }
    return true;
  }

  bool VisitDeclaratorDecl(DeclaratorDecl *D) {
    const TypeSourceInfo *TSI = D->getTypeSourceInfo();
    if (TSI == nullptr || !S.inMainFile(D)) {
      return true;
    }
    bool Qualified = false;
    for (TypeLoc L = TSI->getTypeLoc(); !L.isNull(); L = L.getNextTypeLoc()) {
      if (L.getAs<QualifiedTypeLoc>()) {
        Qualified = true;
        continue;
      }
      if (L.getAs<AutoTypeLoc>()) {
        AutoUse &U = Uses[L.getBeginLoc()];
        ++U.Declarators;
        U.Qualified = U.Qualified || Qualified;
        if (const AutoType *AT = D->getType()->getContainedAutoType(); AT != nullptr && AT->isDeduced()) {
          U.Deduced = AT;
        }
        break;
      }
      Qualified = false;
    }
    return true;
  }

  bool VisitAutoTypeLoc(AutoTypeLoc TL) {
    if (S.inMainFile(S.SM.getExpansionLoc(TL.getBeginLoc()))) {
      Autos.push_back(TL);
    }
    return true;
  }

  void finish() {
    const cxxr::TypeSpeller Speller(S);
    std::set<SourceLocation> Done;
    for (const AutoTypeLoc &TL : Autos) {
      if (Skip.contains(TL.getBeginLoc()) || !Done.insert(TL.getBeginLoc()).second) {
        continue;
      }
      rewrite(TL, Speller);
    }
  }

private:
  cxxr::Session &S;
  std::vector<AutoTypeLoc> Autos;
  std::set<SourceLocation> Skip;
  std::map<SourceLocation, AutoUse> Uses;

  static bool isClosure(QualType T) {
    while (true) {
      if (const auto *P = T->getAs<PointerType>()) {
        T = P->getPointeeType();
      } else if (const auto *R = T->getAs<ReferenceType>()) {
        T = R->getPointeeType();
      } else {
        break;
      }
    }
    const auto *RD = T->getAsCXXRecordDecl();
    return RD != nullptr && RD->isLambda();
  }

  static bool isInitializerList(QualType T) {
    const auto *RD = T->getAsCXXRecordDecl();
    return RD != nullptr && RD->isInStdNamespace() && RD->getName() == "initializer_list";
  }

  void rewrite(const AutoTypeLoc &TL, const cxxr::TypeSpeller &Speller) {
    const SourceLocation Loc = TL.getBeginLoc();
    const auto Use = Uses.find(Loc);
    const AutoType *AT = TL.getTypePtr();
    if (Use != Uses.end() && Use->second.Deduced != nullptr) {
      AT = Use->second.Deduced;
    }
    if (AT->isDecltypeAuto()) {
      S.finding(Loc, "decltype(auto) kept: its deduction keeps references and value categories");
      return;
    }
    const QualType Deduced = AT->getDeducedType();
    if (Deduced.isNull() || AT->isDependentType() || Deduced->isDependentType()) {
      S.finding(Loc, "auto kept: its type depends on a template parameter or is not deduced here");
      return;
    }
    if (isClosure(Deduced)) {
      return;
    }
    if (isInitializerList(Deduced)) {
      S.finding(Loc, "auto kept: it deduces std::initializer_list from a braced list");
      return;
    }
    if (Deduced->isReferenceType()) {
      S.finding(Loc, "auto&& kept: it deduces a reference, and a written reference does not collapse");
      return;
    }
    if (Deduced->isPointerType()) {
      if (Use == Uses.end()) {
        S.finding(Loc, "auto kept: it deduces a pointer outside a declaration");
        return;
      }
      if (Use->second.Qualified) {
        S.finding(Loc, "auto kept: a qualifier on an auto that deduces a pointer qualifies the pointer");
        return;
      }
      if (Use->second.Declarators > 1) {
        S.finding(Loc, "auto kept: it deduces a pointer for several declarators");
        return;
      }
    }
    std::string Why;
    const std::optional<std::string> Sp = Speller.spell(Deduced, Loc, Why);
    if (!Sp) {
      S.finding(Loc, "auto kept: " + Why);
      return;
    }
    const CharSourceRange R = S.fileRange(TL.getSourceRange());
    if (R.isInvalid() || !llvm::StringRef(S.text(R)).ends_with("auto")) {
      S.finding(Loc, "auto kept: written inside a macro expansion");
      return;
    }
    if (!S.replace(R, *Sp)) {
      S.finding(Loc, "auto kept: the edit overlaps another edit");
      return;
    }
    if (Sp->find("std::") != std::string::npos) {
      S.ensureRuntime();
    }
  }
};

void run(cxxr::Session &S) {
  AutoVisitor V(S);
  V.TraverseDecl(S.Ctx.getTranslationUnitDecl());
  V.finish();
}

const cxxr::RegisterPass Reg("auto", "auto -> the deduced type, spelled", run);

} // namespace
