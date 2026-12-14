// Pass default-args: every call that relies on a default argument gets the
// argument written out, and the default leaves the declaration once no call
// relies on it (docs/cxx-passes.md). Rust has no default arguments
// (docs/bijection.md section 7).
//
//   void show(std::int32_t v, std::int32_t base = 10);  show(x);
//   ->
//   void show(std::int32_t v, std::int32_t base);       show(x, 10);
//
// Why the program is the same program:
//
// * A default argument is evaluated at each call as if it were written
//   there: the parameter is copy-initialized from it ([dcl.fct.default]).
//   Writing it at the call copy-initializes the parameter from the same
//   expression, with the same conversion. Only defaults whose written part
//   means the same everywhere are written: literals, enumerators and
//   constexpr variables at namespace scope, combined by built-in operators
//   (no call, no local, no parameter, no `this`, no macro). Names are
//   written fully qualified, and only when every component of the
//   qualified name is declared exactly once in the translation unit and is
//   no macro, so lookup at the call site cannot find anything else. Such an
//   expression has no effect, so its order among the other arguments does
//   not matter.
// * The call itself still binds to the same function: the function's name
//   is not shared with any other function (free functions: none in the
//   translation unit; methods: none in the class and its bases), so the
//   extra arguments cannot make another candidate viable, and argument
//   dependent lookup on their types finds nothing new. Constructors (the
//   implicit copy and move constructors always compete), operators,
//   virtual functions (the default depends on the static type) and
//   templates (an explicit argument takes part in deduction) are refused.
// * A call inside a template instantiation is the template's text: it is
//   written only through the template itself, where the call is not
//   dependent and so binds to the same function in every instantiation. A
//   dependent call keeps the default.
// * The default is removed from every declaration that writes it only when
//   no call in the translation unit relies on it any more and every call
//   of the program is in the translation unit: whole program, or internal
//   linkage. The defaults removed are those before the first parameter some
//   remaining call relies on, so the declaration stays well formed.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"

#include "clang/AST/DeclCXX.h"
#include "clang/AST/ExprCXX.h"
#include "clang/AST/ParentMapContext.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/Lex/Lexer.h"

#include <algorithm>
#include <limits>
#include <map>
#include <set>

using namespace clang;

namespace {

// Every identifier declared in the translation unit, with the declarations
// that carry it (canonical, injected class names left out: they name the
// class itself).
class NameCollector : public RecursiveASTVisitor<NameCollector> {
public:
  std::map<const IdentifierInfo *, std::set<const Decl *>> Names;

  [[nodiscard]] bool shouldVisitImplicitCode() const { return true; }

  bool VisitNamedDecl(NamedDecl *D) {
    const IdentifierInfo *II = D->getIdentifier();
    if (II == nullptr) {
      return true;
    }
    if (const auto *RD = dyn_cast<CXXRecordDecl>(D); RD != nullptr && RD->isInjectedClassName()) {
      return true;
    }
    Names[II].insert(D->getCanonicalDecl());
    return true;
  }
};

// One call that relies on defaults.
struct Use {
  const Expr *Call = nullptr;
  const FunctionDecl *Callee = nullptr; // canonical
  unsigned First = 0;                   // index of the first defaulted argument
  bool InInstantiation = false;
  SourceLocation RParen;
};

class DefaultArgsVisitor : public RecursiveASTVisitor<DefaultArgsVisitor> {
public:
  DefaultArgsVisitor(cxxr::Session &S, const NameCollector &N) : S(S), N(N) {}

  [[nodiscard]] bool shouldVisitTemplateInstantiations() const { return true; }

  bool VisitFunctionDecl(FunctionDecl *FD) {
    if (S.inMainFile(FD)) {
      for (const ParmVarDecl *P : FD->parameters()) {
        if (P->hasDefaultArg() && !P->hasInheritedDefaultArg()) {
          WithDefaults.insert(FD->getCanonicalDecl());
        }
      }
    }
    return true;
  }

  bool VisitCallExpr(CallExpr *CE) {
    const FunctionDecl *F = CE->getDirectCallee();
    if (F == nullptr) {
      return true;
    }
    std::optional<unsigned> First;
    for (unsigned I = 0; I < CE->getNumArgs(); ++I) {
      if (isa<CXXDefaultArgExpr>(CE->getArg(I))) {
        First = I;
        break;
      }
    }
    if (!First) {
      return true;
    }
    // In a call of an operator() the callee object is argument 0.
    const unsigned Offset = isa<CXXOperatorCallExpr>(CE) && isa<CXXMethodDecl>(F) ? 1 : 0;
    record(CE, F, *First - Offset, CE->getRParenLoc());
    return true;
  }

  bool VisitCXXConstructExpr(CXXConstructExpr *CE) {
    for (unsigned I = 0; I < CE->getNumArgs(); ++I) {
      if (isa<CXXDefaultArgExpr>(CE->getArg(I))) {
        record(CE, CE->getConstructor(), I, CE->getParenOrBraceRange().getEnd());
        break;
      }
    }
    return true;
  }

  bool VisitCXXDefaultArgExpr(CXXDefaultArgExpr *E) {
    AllDefaultUses.push_back(E);
    return true;
  }

  void finish() {
    // Calls written out, by the location of their closing parenthesis.
    std::map<SourceLocation, bool> Written;
    std::map<const FunctionDecl *, unsigned> FirstKept;
    auto Keep = [&](const FunctionDecl *F, unsigned I) {
      auto [It, New] = FirstKept.emplace(F, I);
      if (!New) {
        It->second = std::min(It->second, I);
      }
    };
    for (const Use &U : Uses) {
      if (U.InInstantiation) {
        continue;
      }
      const bool Done = writeOut(U);
      Written[U.RParen] = Done;
      if (!Done) {
        Keep(U.Callee, U.First);
      }
    }
    for (const Use &U : Uses) {
      if (!U.InInstantiation) {
        continue;
      }
      const auto It = Written.find(U.RParen);
      if (It == Written.end() || !It->second) {
        Keep(U.Callee, U.First);
        if (It == Written.end() && eligible(U.Callee) == std::nullopt) {
          S.finding(U.Call->getBeginLoc(),
                    "default argument of '" + U.Callee->getNameAsString() +
                        "' kept: relied on by a call in a template whose callee depends on the template "
                        "arguments");
        }
      }
    }
    // Uses of defaults this pass does not write (in a new-expression, an
    // implicit construction): their defaults stay.
    for (const CXXDefaultArgExpr *E : AllDefaultUses) {
      if (Seen.contains(E)) {
        continue;
      }
      const auto *F = dyn_cast<FunctionDecl>(E->getParam()->getDeclContext());
      if (F == nullptr) {
        continue;
      }
      Keep(F->getCanonicalDecl(), E->getParam()->getFunctionScopeIndex());
    }
    for (const FunctionDecl *F : WithDefaults) {
      const auto It = FirstKept.find(F);
      removeDefaults(F, It == FirstKept.end() ? std::numeric_limits<unsigned>::max() : It->second);
    }
  }

private:
  cxxr::Session &S;
  const NameCollector &N;
  std::vector<Use> Uses;
  std::set<const CXXDefaultArgExpr *> Seen;
  std::vector<const CXXDefaultArgExpr *> AllDefaultUses;
  std::set<const FunctionDecl *> WithDefaults;
  std::map<const FunctionDecl *, std::optional<std::string>> Eligible;
  std::set<const FunctionDecl *> Reported;

  void record(const Expr *Call, const FunctionDecl *F, unsigned First, SourceLocation RParen) {
    for (const Stmt *C : Call->children()) {
      if (const auto *D = dyn_cast_or_null<CXXDefaultArgExpr>(C)) {
        Seen.insert(D);
      }
    }
    if (!S.inMainFile(F)) {
      // A function of a header (the standard library's defaults, mostly):
      // its declaration cannot change here, so neither do its calls.
      return;
    }
    Use U;
    U.Call = Call;
    U.Callee = F->getCanonicalDecl();
    U.First = First;
    U.RParen = RParen;
    U.InInstantiation = inInstantiation(Call);
    Uses.push_back(U);
  }

  // The call is in the body of an instantiated template (its text is the
  // template's).
  [[nodiscard]] bool inInstantiation(const Stmt *Call) const {
    for (const DeclContext *DC = enclosingContext(Call); DC != nullptr; DC = DC->getParent()) {
      if (const auto *FD = dyn_cast<FunctionDecl>(DC); FD != nullptr && FD->isTemplateInstantiation()) {
        return true;
      }
      if (const auto *RD = dyn_cast<CXXRecordDecl>(DC);
          RD != nullptr && RD->getTemplateSpecializationKind() != TSK_Undeclared) {
        return true;
      }
    }
    return false;
  }

  [[nodiscard]] const DeclContext *enclosingContext(const Stmt *St) const {
    DynTypedNodeList Parents = S.Ctx.getParents(*St);
    while (!Parents.empty()) {
      const DynTypedNode &P = Parents[0];
      if (const auto *D = P.get<Decl>()) {
        if (const auto *DC = dyn_cast<DeclContext>(D)) {
          return DC;
        }
        return D->getDeclContext();
      }
      Parents = S.Ctx.getParents(P);
    }
    return nullptr;
  }

  // Why the defaults of F cannot be written at its calls, or nullopt.
  std::optional<std::string> eligible(const FunctionDecl *F) {
    const auto It = Eligible.find(F);
    if (It != Eligible.end()) {
      return It->second;
    }
    std::optional<std::string> Why = whyNot(F);
    Eligible.emplace(F, Why);
    return Why;
  }

  std::optional<std::string> whyNot(const FunctionDecl *F) const {
    for (const FunctionDecl *R : F->redecls()) {
      if (!S.inMainFile(R)) {
        return "it is also declared outside the main file";
      }
      if (R->isLocalExternDecl()) {
        return "it is redeclared at block scope";
      }
    }
    if (isa<CXXConstructorDecl>(F)) {
      return "the implicit copy and move constructors compete with every constructor";
    }
    if (const auto *M = dyn_cast<CXXMethodDecl>(F); M != nullptr && M->getParent()->isLambda()) {
      return "it is the call operator of a lambda";
    }
    if (F->isOverloadedOperator() || F->getDeclName().getNameKind() != DeclarationName::Identifier) {
      return "it is an operator";
    }
    if (F->isTemplated() || F->getTemplateSpecializationKind() != TSK_Undeclared) {
      return "it is a template, where an explicit argument takes part in deduction";
    }
    if (const auto *M = dyn_cast<CXXMethodDecl>(F)) {
      if (M->isVirtual()) {
        return "it is virtual: the default depends on the static type of the object";
      }
      const CXXRecordDecl *RD = M->getParent();
      if (sharesName(RD, M)) {
        return "another method of the class or a base is named '" + F->getNameAsString() + "'";
      }
      return std::nullopt;
    }
    const IdentifierInfo *II = F->getIdentifier();
    const auto NIt = N.Names.find(II);
    if (NIt != N.Names.end()) {
      for (const Decl *D : NIt->second) {
        if (D == F->getCanonicalDecl() || isa<CXXMethodDecl>(D)) {
          continue;
        }
        if (isa<FunctionDecl>(D) || isa<FunctionTemplateDecl>(D) || isa<UsingShadowDecl>(D)) {
          return "another function is named '" + F->getNameAsString() + "'";
        }
      }
    }
    return std::nullopt;
  }

  [[nodiscard]] static bool sharesName(const CXXRecordDecl *RD, const CXXMethodDecl *M) {
    auto Other = [&](const CXXRecordDecl *C) {
      return std::ranges::any_of(C->lookup(M->getDeclName()), [&](const NamedDecl *D) {
        return D->getCanonicalDecl() != M->getCanonicalDecl();
      });
    };
    if (Other(RD)) {
      return true;
    }
    if (!RD->hasDefinition()) {
      return true;
    }
    bool Found = false;
    RD->forallBases([&](const CXXRecordDecl *Base) {
      if (Other(Base)) {
        Found = true;
      }
      return true;
    });
    return Found;
  }

  // The default argument of P as it can be written at any call, or why not.
  std::optional<std::string> spell(const ParmVarDecl *P, std::string &Why) {
    const Expr *Def = P->getDefaultArg();
    if (Def == nullptr) {
      Why = "the default argument is not available";
      return std::nullopt;
    }
    const Expr *Written = stripConversion(Def);
    if (!constantForm(Written, Why)) {
      return std::nullopt;
    }
    std::string NameWhy;
    cxxr::Rebuilder RB(S, [&](const Stmt *Node, cxxr::Rebuilder &) -> std::optional<std::string> {
      const auto *DRE = dyn_cast<DeclRefExpr>(Node);
      if (DRE == nullptr) {
        return std::nullopt;
      }
      const std::optional<std::string> Q = qualified(DRE->getDecl(), NameWhy);
      return Q ? Q : std::optional<std::string>("");
    });
    std::optional<std::string> Text = RB.text(Written);
    if (!NameWhy.empty()) {
      Why = NameWhy;
      return std::nullopt;
    }
    if (!Text) {
      Why = "the default argument is written in a macro";
      return std::nullopt;
    }
    return Text;
  }

  // The written part of a default argument: what remains under the
  // implicit conversion to the parameter's type, which a written argument
  // undergoes in the same way.
  static const Expr *stripConversion(const Expr *E) {
    while (true) {
      if (const auto *EWC = dyn_cast<ExprWithCleanups>(E)) {
        E = EWC->getSubExpr();
      } else if (const auto *MTE = dyn_cast<MaterializeTemporaryExpr>(E)) {
        E = MTE->getSubExpr();
      } else if (const auto *BTE = dyn_cast<CXXBindTemporaryExpr>(E)) {
        E = BTE->getSubExpr();
      } else if (const auto *ICE = dyn_cast<ImplicitCastExpr>(E)) {
        E = ICE->getSubExpr();
      } else if (const auto *CE = dyn_cast<CXXConstructExpr>(E); CE != nullptr && implicitConversion(CE)) {
        E = CE->getArg(0);
      } else {
        return E;
      }
    }
  }

  // A converting construction nobody wrote: one written argument, the rest
  // (an allocator, say) the constructor's own defaults.
  static bool implicitConversion(const CXXConstructExpr *CE) {
    if (isa<CXXTemporaryObjectExpr>(CE) || CE->getNumArgs() == 0 || CE->getParenOrBraceRange().isValid() ||
        CE->isListInitialization()) {
      return false;
    }
    for (unsigned I = 1; I < CE->getNumArgs(); ++I) {
      if (!isa<CXXDefaultArgExpr>(CE->getArg(I))) {
        return false;
      }
    }
    return !isa<CXXDefaultArgExpr>(CE->getArg(0));
  }

  // Literals, enumerators and constexpr namespace-scope variables combined
  // by built-in operators, written without macros.
  bool constantForm(const Expr *E, std::string &Why) const {
    if (E->getBeginLoc().isMacroID() || E->getEndLoc().isMacroID()) {
      Why = "the default argument is written in a macro";
      return false;
    }
    if (const auto *PE = dyn_cast<ParenExpr>(E)) {
      return constantForm(PE->getSubExpr(), Why);
    }
    if (const auto *ICE = dyn_cast<ImplicitCastExpr>(E)) {
      if (ICE->getCastKind() == CK_UserDefinedConversion || ICE->getCastKind() == CK_ConstructorConversion) {
        Why = "the default argument calls a conversion function";
        return false;
      }
      return constantForm(ICE->getSubExpr(), Why);
    }
    if (isa<IntegerLiteral, CharacterLiteral, CXXBoolLiteralExpr, StringLiteral, CXXNullPtrLiteralExpr,
            FloatingLiteral>(E)) {
      return true;
    }
    if (const auto *DRE = dyn_cast<DeclRefExpr>(E)) {
      const ValueDecl *D = DRE->getDecl();
      if (DRE->hasExplicitTemplateArgs()) {
        Why = "the default argument names a variable template";
        return false;
      }
      if (isa<EnumConstantDecl>(D)) {
        return true;
      }
      if (const auto *VD = dyn_cast<VarDecl>(D); VD != nullptr && VD->isConstexpr() &&
                                                 VD->hasGlobalStorage() && !VD->isStaticDataMember() &&
                                                 VD->getDeclContext()->getRedeclContext()->isFileContext()) {
        return true;
      }
      Why = "the default argument names '" + D->getNameAsString() +
            "', which is not an enumerator or a constexpr variable at namespace scope";
      return false;
    }
    if (const auto *UO = dyn_cast<UnaryOperator>(E)) {
      switch (UO->getOpcode()) {
      case UO_Minus:
      case UO_Plus:
      case UO_Not:
      case UO_LNot:
        return constantForm(UO->getSubExpr(), Why);
      default:
        break;
      }
    }
    if (const auto *BO = dyn_cast<BinaryOperator>(E);
        BO != nullptr && !BO->isAssignmentOp() && BO->getOpcode() != BO_Comma && !BO->isPtrMemOp()) {
      return constantForm(BO->getLHS(), Why) && constantForm(BO->getRHS(), Why);
    }
    if (const auto *CO = dyn_cast<ConditionalOperator>(E)) {
      return constantForm(CO->getCond(), Why) && constantForm(CO->getTrueExpr(), Why) &&
             constantForm(CO->getFalseExpr(), Why);
    }
    if (isa<CallExpr, CXXConstructExpr>(E)) {
      Why = "the default argument calls a function";
      return false;
    }
    Why = "the default argument is not a literal, an enumerator or a constexpr variable at namespace scope";
    return false;
  }

  // An identifier declared exactly once in the translation unit and never
  // a macro: lookup of it from anywhere finds that declaration or nothing.
  [[nodiscard]] bool unique(const NamedDecl *D) const {
    const IdentifierInfo *II = D->getIdentifier();
    if (II == nullptr || II->hadMacroDefinition()) {
      return false;
    }
    const auto It = N.Names.find(II);
    return It != N.Names.end() && It->second.size() == 1 && *It->second.begin() == D->getCanonicalDecl();
  }

  // The fully qualified name of an enumerator or namespace-scope variable,
  // when every component of it is unique.
  std::optional<std::string> qualified(const ValueDecl *D, std::string &Why) const {
    std::vector<const NamedDecl *> Parts = {D};
    for (const DeclContext *DC = D->getDeclContext(); !DC->isTranslationUnit(); DC = DC->getParent()) {
      if (const auto *ED = dyn_cast<EnumDecl>(DC)) {
        if (ED->isScoped()) {
          Parts.push_back(ED);
        }
      } else if (const auto *NS = dyn_cast<NamespaceDecl>(DC)) {
        if (NS->isInline()) {
          Why = "the default argument names '" + D->getNameAsString() + "' in an inline namespace";
          return std::nullopt;
        }
        if (!NS->isAnonymousNamespace()) {
          Parts.push_back(NS);
        }
      } else if (!isa<LinkageSpecDecl>(DC) && !isa<ExternCContextDecl>(DC)) {
        Why = "the default argument names '" + D->getNameAsString() + "', declared in a class or a function";
        return std::nullopt;
      }
    }
    std::ranges::reverse(Parts);
    std::string Out;
    for (const NamedDecl *Part : Parts) {
      if (!unique(Part)) {
        Why = "the default argument names '" + D->getNameAsString() + "' and '" + Part->getNameAsString() +
              "' is declared more than once in the translation unit";
        return std::nullopt;
      }
      Out += (Out.empty() ? "" : "::") + Part->getNameAsString();
    }
    return Out;
  }

  // Writes out the defaults one call relies on. Returns false (with a
  // finding) when the call keeps them.
  bool writeOut(const Use &U) {
    if (std::optional<std::string> Why = eligible(U.Callee)) {
      if (Reported.insert(U.Callee).second) {
        S.finding(U.Callee->getLocation(),
                  "default arguments of '" + U.Callee->getNameAsString() + "' kept: " + *Why);
      }
      return false;
    }
    const FunctionDecl *F = U.Callee->getMostRecentDecl();
    std::string Args;
    for (unsigned I = U.First; I < F->getNumParams(); ++I) {
      std::string Why;
      std::optional<std::string> T = spell(F->getParamDecl(I), Why);
      if (!T) {
        S.finding(U.Call->getBeginLoc(),
                  "default argument of '" + F->getNameAsString() + "' not written at this call: " + Why);
        return false;
      }
      Args += (Args.empty() ? "" : ", ") + *T;
    }
    if (!S.inMainFile(U.RParen)) {
      S.finding(U.Call->getBeginLoc(), "default argument of '" + F->getNameAsString() +
                                           "' not written at this call: it is in a macro");
      return false;
    }
    const unsigned Written = U.First + (isa<CXXOperatorCallExpr>(U.Call) ? 1 : 0);
    const std::string Text = (Written > 0 ? ", " : "") + Args;
    if (!S.insertBefore(U.RParen, Text)) {
      S.finding(U.Call->getBeginLoc(), "default argument of '" + F->getNameAsString() +
                                           "' not written at this call: overlapping edit");
      return false;
    }
    return true;
  }

  // Removes the defaults of F's parameters before index Keep from every
  // declaration that writes them.
  void removeDefaults(const FunctionDecl *F, unsigned Keep) {
    if (std::optional<std::string> Why = eligible(F)) {
      if (Reported.insert(F).second) {
        S.finding(F->getLocation(), "default arguments of '" + F->getNameAsString() + "' kept: " + *Why);
      }
      return;
    }
    if (Keep == 0) {
      return;
    }
    if (F->isExternallyVisible() && !S.Opts.WholeProgram) {
      S.finding(F->getLocation(), "default arguments of '" + F->getNameAsString() +
                                      "' kept: it has external linkage and calls in other translation units "
                                      "may rely on them");
      return;
    }
    // Every edit is checked before any is made.
    std::vector<CharSourceRange> Ranges;
    for (const FunctionDecl *R : F->redecls()) {
      for (unsigned I = 0; I < R->getNumParams() && I < Keep; ++I) {
        const ParmVarDecl *P = R->getParamDecl(I);
        if (!P->hasDefaultArg() || P->hasInheritedDefaultArg()) {
          continue;
        }
        const CharSourceRange CR = defaultRange(P);
        if (CR.isInvalid()) {
          S.finding(P->getLocation(),
                    "default argument of '" + F->getNameAsString() + "' kept: its declaration is in a macro");
          return;
        }
        Ranges.push_back(CR);
      }
    }
    for (const CharSourceRange &CR : Ranges) {
      S.replace(CR, "");
    }
  }

  // The text ` = default` of a parameter: from the end of the token before
  // `=` to the end of the default argument.
  CharSourceRange defaultRange(const ParmVarDecl *P) const {
    const SourceRange DR = P->getDefaultArgRange();
    const SourceLocation Begin = P->getBeginLoc();
    if (!S.inMainFile(Begin) || DR.isInvalid() || !S.inMainFile(DR.getBegin()) ||
        !S.inMainFile(DR.getEnd())) {
      return {};
    }
    const unsigned DefOff = S.SM.getFileOffset(DR.getBegin());
    SourceLocation Loc = Begin;
    SourceLocation PrevEnd;
    SourceLocation EqPrevEnd;
    while (S.SM.getFileOffset(Loc) < DefOff) {
      Token Tok;
      if (Lexer::getRawToken(Loc, Tok, S.SM, S.LO, /*IgnoreWhiteSpace=*/true)) {
        return {};
      }
      if (S.SM.getFileOffset(Tok.getLocation()) >= DefOff) {
        break;
      }
      if (Tok.is(tok::equal)) {
        EqPrevEnd = PrevEnd;
      }
      PrevEnd = Tok.getEndLoc();
      Loc = Tok.getEndLoc();
    }
    if (EqPrevEnd.isInvalid()) {
      return {};
    }
    const SourceLocation End = Lexer::getLocForEndOfToken(DR.getEnd(), 0, S.SM, S.LO);
    return CharSourceRange::getCharRange(EqPrevEnd, End);
  }
};

void run(cxxr::Session &S) {
  NameCollector N;
  N.TraverseDecl(S.Ctx.getTranslationUnitDecl());
  DefaultArgsVisitor V(S, N);
  V.TraverseDecl(S.Ctx.getTranslationUnitDecl());
  V.finish();
}

const cxxr::RegisterPass Reg("default-args", "write default arguments at every call, then drop them", run);

} // namespace
