// Pass aliases: the `typedef` and `using` aliases a program declares are
// replaced by the type they name, and their declarations removed
// (docs/cxx-passes.md).
//
//   using Grid = std::vector<std::vector<int>>;     (removed)
//   Grid g(3);                ->  std::vector<std::vector<std::int32_t>> g(3);
//   typedef struct Node {..} Node;  ->  struct Node {..};
//
// Proof. An alias is another name for the same type ([dcl.typedef]): every
// written use of it can be replaced by a spelling of that type without
// changing the program, provided the text denotes that type at that point
// (TypeSpeller, visible_type.hpp) and the substitution is a type
// substitution, which text is not in two places, refused:
// - a qualifier on an alias of a pointer (`const P p` is `T* const`, while
//   `const T* p` is another type), and an alias of a pointer shared by
//   several declarators (`P a, b` would make b a T);
// - an alias of a reference, which `R&` would turn into `T&&`.
// Once no use is left the declaration names nothing and is removed. Only
// aliases of the main file are touched (size_t, int32_t... are the
// library's), and only at namespace or block scope: a member alias may be
// named through a template parameter (`T::value_type`), which no visible
// use shows. `typedef struct S {..} S;` loses its typedef wrapper: the
// struct's own name denotes the same type. Refused with a finding, the
// alias kept: aliases of arrays, functions and types without a spelling,
// alias templates, member aliases, typedefs naming an unnamed struct,
// declarations of several names, uses in macros, uses outside the main
// file or through a using-declaration.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"
#include "passes/visible_type.hpp"

#include "clang/AST/DeclCXX.h"
#include "clang/AST/DeclTemplate.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/AST/TypeLoc.h"
#include "clang/Lex/Lexer.h"

#include <map>
#include <set>
#include <vector>

using namespace clang;

namespace {

struct Use {
  SourceRange Range;  // what to replace: the name, with its qualifier if any
  SourceLocation Loc; // the name
};

struct Alias {
  std::vector<const TypedefNameDecl *> Decls;
  std::vector<Use> Uses;
  std::string Refused;                                      // why the alias is not handled at all
  std::vector<std::pair<SourceLocation, std::string>> Kept; // uses not rewritten
};

class AliasVisitor : public RecursiveASTVisitor<AliasVisitor> {
public:
  explicit AliasVisitor(cxxr::Session &S) : S(S) {}

  bool TraverseQualifiedTypeLoc(QualifiedTypeLoc TL) {
    TypeLoc U = TL.getUnqualifiedLoc();
    if (const auto E = U.getAs<ElaboratedTypeLoc>()) {
      U = E.getNamedTypeLoc();
    }
    Qualified.insert(U.getBeginLoc());
    return RecursiveASTVisitor::TraverseQualifiedTypeLoc(TL);
  }

  bool VisitDeclaratorDecl(DeclaratorDecl *D) {
    if (const TypeSourceInfo *TSI = D->getTypeSourceInfo()) {
      ++SpecUsers[TSI->getTypeLoc().getBeginLoc()];
    }
    return true;
  }

  bool VisitTypedefNameDecl(TypedefNameDecl *D) {
    if (!S.inMainFile(D)) {
      return true;
    }
    ++DeclStarts[D->getBeginLoc()];
    if (const TypeSourceInfo *TSI = D->getTypeSourceInfo()) {
      ++SpecUsers[TSI->getTypeLoc().getBeginLoc()];
    }
    Alias &A = Aliases[D->getCanonicalDecl()];
    A.Decls.push_back(D);
    return true;
  }

  bool VisitElaboratedTypeLoc(ElaboratedTypeLoc TL) {
    if (TL.getQualifierLoc()) {
      if (const auto T = TL.getNamedTypeLoc().getAs<TypedefTypeLoc>()) {
        Outer[T.getBeginLoc()] = TL.getSourceRange();
      }
    }
    return true;
  }

  bool VisitTypedefTypeLoc(TypedefTypeLoc TL) {
    const TypedefNameDecl *D = TL.getTypedefNameDecl();
    if (D == nullptr || !S.inMainFile(D)) {
      return true;
    }
    Alias &A = Aliases[D->getCanonicalDecl()];
    const SourceLocation Loc = TL.getBeginLoc();
    if (!S.SM.isInMainFile(S.SM.getExpansionLoc(Loc))) {
      A.Kept.emplace_back(D->getLocation(), "used outside the main file");
      return true;
    }
    SourceRange R = TL.getSourceRange();
    if (const auto It = Outer.find(Loc); It != Outer.end()) {
      R = It->second;
    }
    A.Uses.push_back(Use{.Range = R, .Loc = Loc});
    return true;
  }

  bool VisitUsingShadowDecl(UsingShadowDecl *D) {
    if (const auto *T = dyn_cast<TypedefNameDecl>(D->getTargetDecl()); T != nullptr && S.inMainFile(T)) {
      Aliases[T->getCanonicalDecl()].Kept.emplace_back(D->getLocation(), "named by a using-declaration");
    }
    return true;
  }

  void finish() {
    const cxxr::TypeSpeller Speller(S);
    std::vector<SourceRange> Removed;
    std::vector<Alias *> Order;
    for (auto &[Canon, A] : Aliases) {
      if (A.Decls.empty()) {
        continue;
      }
      classify(A);
      Order.push_back(&A);
    }
    // Which declarations go: those of an alias every use of which can be
    // rewritten. A use inside a removed declaration goes with it.
    std::map<const Alias *, bool> Removable;
    for (Alias *A : Order) {
      if (!A->Refused.empty()) {
        S.finding(A->Decls.front()->getLocation(), "alias kept: " + A->Refused);
        continue;
      }
      for (const Use &U : A->Uses) {
        std::string Why;
        if (!usable(*A, U, Speller, Why)) {
          A->Kept.emplace_back(U.Loc, Why);
        }
      }
      std::string Why = removable(*A);
      if (Why.empty() && A->Kept.empty()) {
        Removable[A] = true;
        for (const TypedefNameDecl *D : A->Decls) {
          Removed.push_back(D->getSourceRange());
        }
      } else if (Why.empty()) {
        Why = "not every use could be rewritten";
      }
      if (!Why.empty()) {
        S.finding(A->Decls.front()->getLocation(), "alias declaration kept: " + Why);
      }
      for (const auto &[Loc, Msg] : A->Kept) {
        S.finding(Loc, "alias use kept: " + Msg);
      }
    }
    for (const Alias *A : Order) {
      if (!A->Refused.empty()) {
        continue;
      }
      for (const Use &U : A->Uses) {
        if (inside(U.Loc, Removed)) {
          continue;
        }
        std::string Why;
        const std::optional<std::string> Sp =
            usable(*A, U, Speller, Why) ? Speller.spell(underlying(*A), U.Loc, Why) : std::nullopt;
        if (!Sp) {
          continue;
        }
        if (S.replace(U.Range, *Sp) && Sp->find("std::") != std::string::npos) {
          S.ensureRuntime();
        }
      }
      if (Removable[A]) {
        for (const TypedefNameDecl *D : A->Decls) {
          remove(D);
        }
      }
    }
  }

private:
  cxxr::Session &S;
  std::map<const TypedefNameDecl *, Alias> Aliases;
  std::map<SourceLocation, SourceRange> Outer;
  std::set<SourceLocation> Qualified;
  std::map<SourceLocation, unsigned> SpecUsers;
  std::map<SourceLocation, unsigned> DeclStarts;

  static QualType underlying(const Alias &A) { return A.Decls.front()->getUnderlyingType(); }

  // The tag a `typedef struct S {..} S;` declares inside the typedef.
  static const TagDecl *ownedTag(const TypedefNameDecl *D) {
    if (const auto *E = dyn_cast<ElaboratedType>(D->getUnderlyingType().getTypePtr())) {
      return E->getOwnedTagDecl();
    }
    return nullptr;
  }

  void classify(Alias &A) const {
    const TypedefNameDecl *D = A.Decls.front();
    const QualType T = underlying(A);
    if (const auto *TA = dyn_cast<TypeAliasDecl>(D);
        TA != nullptr && TA->getDescribedAliasTemplate() != nullptr) {
      A.Refused = "alias template";
    } else if (D->getDeclContext()->isRecord()) {
      A.Refused = "member alias, which a template may name through its parameter";
    } else if (const TagDecl *Tag = ownedTag(D); Tag != nullptr && Tag->getName().empty()) {
      A.Refused = "it names an unnamed " + std::string(Tag->getKindName());
    } else if (T->isReferenceType()) {
      A.Refused = "alias of a reference type, which a written reference would not collapse";
    } else if (T->isDependentType()) {
      A.Refused = "its type depends on a template parameter";
    } else if (!cxxr::spellType(T, S.Ctx)) {
      A.Refused = "alias of an array, function or type with no spelling in regular C++";
    }
  }

  bool usable(const Alias &A, const Use &U, const cxxr::TypeSpeller &Speller, std::string &Why) const {
    if (S.fileRange(U.Range).isInvalid()) {
      Why = "written inside a macro expansion";
      return false;
    }
    if (underlying(A)->isPointerType() || underlying(A)->isMemberPointerType()) {
      if (Qualified.contains(U.Loc)) {
        Why = "a qualifier on an alias of a pointer qualifies the pointer";
        return false;
      }
      if (const auto It = SpecUsers.find(U.Range.getBegin()); It != SpecUsers.end() && It->second > 1) {
        Why = "an alias of a pointer shared by several declarators";
        return false;
      }
    }
    return Speller.spell(underlying(A), U.Loc, Why).has_value();
  }

  // Why the declarations of A cannot be removed, or "".
  [[nodiscard]] std::string removable(const Alias &A) const {
    for (const TypedefNameDecl *D : A.Decls) {
      if (const auto It = DeclStarts.find(D->getBeginLoc()); It != DeclStarts.end() && It->second > 1) {
        return "it declares several names";
      }
      if (!D->getBeginLoc().isFileID() || !D->getEndLoc().isFileID()) {
        return "declared inside a macro expansion";
      }
      if (const TagDecl *Tag = ownedTag(D); Tag != nullptr && Tag->getBraceRange().isInvalid()) {
        return "it declares the struct it names";
      }
    }
    return "";
  }

  [[nodiscard]] bool inside(SourceLocation L, const std::vector<SourceRange> &Rs) const {
    const SourceLocation E = S.SM.getExpansionLoc(L);
    return std::ranges::any_of(Rs, [&](const SourceRange &R) {
      return !S.SM.isBeforeInTranslationUnit(E, R.getBegin()) &&
             !S.SM.isBeforeInTranslationUnit(R.getEnd(), E);
    });
  }

  void remove(const TypedefNameDecl *D) {
    const SourceManager &SM = S.SM;
    const LangOptions &LO = S.LO;
    const SourceLocation AfterSemi = Lexer::findLocationAfterToken(D->getEndLoc(), tok::semi, SM, LO, false);
    if (AfterSemi.isInvalid()) {
      S.finding(D->getLocation(), "alias declaration kept: no ';' after it");
      return;
    }
    if (const TagDecl *Tag = ownedTag(D)) {
      // typedef struct S {..} S;  ->  struct S {..};
      const SourceLocation AfterBrace = Lexer::getLocForEndOfToken(Tag->getBraceRange().getEnd(), 0, SM, LO);
      const SourceLocation NameEnd = Lexer::getLocForEndOfToken(D->getLocation(), 0, SM, LO);
      S.replace(CharSourceRange::getCharRange(D->getBeginLoc(), Tag->getBeginLoc()), "");
      S.replace(CharSourceRange::getCharRange(AfterBrace, NameEnd), "");
      return;
    }
    // The whole declaration, and its line when it is alone on it.
    const llvm::StringRef Buf = SM.getBufferData(SM.getMainFileID());
    unsigned B = SM.getFileOffset(D->getBeginLoc());
    unsigned E = SM.getFileOffset(AfterSemi);
    unsigned LB = B;
    while (LB > 0 && (Buf[LB - 1] == ' ' || Buf[LB - 1] == '\t')) {
      --LB;
    }
    unsigned LE = E;
    while (LE < Buf.size() && (Buf[LE] == ' ' || Buf[LE] == '\t')) {
      ++LE;
    }
    if ((LB == 0 || Buf[LB - 1] == '\n') && LE < Buf.size() && Buf[LE] == '\n') {
      B = LB;
      E = LE + 1;
      // Between two blank lines, one of them goes too.
      const bool BlankBefore = B >= 2 && Buf[B - 1] == '\n' && Buf[B - 2] == '\n';
      if (BlankBefore && E < Buf.size() && Buf[E] == '\n') {
        ++E;
      }
    }
    const SourceLocation Start = SM.getLocForStartOfFile(SM.getMainFileID());
    S.replace(CharSourceRange::getCharRange(Start.getLocWithOffset(static_cast<int>(B)),
                                            Start.getLocWithOffset(static_cast<int>(E))),
              "");
  }
};

void run(cxxr::Session &S) {
  AliasVisitor V(S);
  V.TraverseDecl(S.Ctx.getTranslationUnitDecl());
  V.finish();
}

const cxxr::RegisterPass Reg("aliases", "typedef / using aliases -> the aliased type", run);

} // namespace
