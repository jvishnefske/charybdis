// Helpers shared by the passes that retire raw pointers and C arrays
// (span, outptr, heap, arrays): the index of every call in the translation
// unit, the rules a function must meet before its signature may change,
// all-or-nothing edit lists, and the walks between an expression and the
// node that consumes it.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#pragma once

#include "common.hpp"

#include "clang/AST/DeclCXX.h"
#include "clang/AST/DeclTemplate.h"
#include "clang/AST/ExprCXX.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/AST/StmtCXX.h"
#include "clang/Lex/Lexer.h"

#include <algorithm>
#include <map>
#include <optional>
#include <set>
#include <string>
#include <utility>
#include <vector>

namespace cxxr::ptr {

// Every call of every function in the translation unit, by the callee's
// canonical declaration, and the functions named anywhere other than as the
// callee of a call (their address is taken, they are bound to a reference,
// named in an unresolved lookup or called from a dependent context): those
// may be called in ways the tool cannot see.
class CallIndex : public clang::RecursiveASTVisitor<CallIndex> {
public:
  explicit CallIndex(const clang::ASTContext &Ctx) {
    TraverseDecl(Ctx.getTranslationUnitDecl());
    for (const clang::DeclRefExpr *Ref : FunctionRefs) {
      if (!CalleeRefs.contains(Ref)) {
        Escaping.insert(canon(Ref->getDecl()));
      }
    }
  }

  [[nodiscard]] const std::vector<const clang::CallExpr *> &calls(const clang::FunctionDecl *FD) const {
    static const std::vector<const clang::CallExpr *> None;
    const auto It = Calls.find(canon(FD));
    return It == Calls.end() ? None : It->second;
  }

  [[nodiscard]] bool escapes(const clang::FunctionDecl *FD) const { return Escaping.contains(canon(FD)); }

  bool VisitCallExpr(clang::CallExpr *CE) {
    const clang::Expr *Callee = CE->getCallee();
    if (Callee == nullptr) {
      return true;
    }
    if (const auto *Ref = llvm::dyn_cast<clang::DeclRefExpr>(Callee->IgnoreParenImpCasts())) {
      CalleeRefs.insert(Ref);
    }
    if (const clang::FunctionDecl *FD = CE->getDirectCallee()) {
      if (CE->isInstantiationDependent()) {
        Escaping.insert(canon(FD));
      } else {
        Calls[canon(FD)].push_back(CE);
      }
    }
    return true;
  }

  bool VisitDeclRefExpr(clang::DeclRefExpr *Ref) {
    if (llvm::isa<clang::FunctionDecl>(Ref->getDecl())) {
      FunctionRefs.push_back(Ref);
    }
    return true;
  }

  bool VisitOverloadExpr(clang::OverloadExpr *E) {
    for (const clang::NamedDecl *D : E->decls()) {
      const clang::NamedDecl *U = D->getUnderlyingDecl();
      if (const auto *FD = llvm::dyn_cast<clang::FunctionDecl>(U)) {
        Escaping.insert(canon(FD));
      } else if (const auto *FT = llvm::dyn_cast<clang::FunctionTemplateDecl>(U)) {
        Escaping.insert(canon(FT->getTemplatedDecl()));
      }
    }
    return true;
  }

private:
  std::map<const clang::Decl *, std::vector<const clang::CallExpr *>> Calls;
  std::set<const clang::Decl *> Escaping;
  std::set<const clang::DeclRefExpr *> CalleeRefs;
  std::vector<const clang::DeclRefExpr *> FunctionRefs;

  static const clang::Decl *canon(const clang::Decl *D) { return D->getCanonicalDecl(); }
};

// Why the signature of FD may not change, or nullopt when it may: every call
// of it must be visible and rewritable. It must be a free function defined in
// the main file, every declaration of it there, not main, not a template, not
// an operator, not extern "C", not overloaded, never named other than as a
// callee, and either internal or the translation unit the whole program.
inline std::optional<std::string> signatureRefusal(const clang::FunctionDecl *FD, const Session &S,
                                                   const CallIndex &Calls) {
  if (FD->isMain()) {
    return "it is main";
  }
  if (llvm::isa<clang::CXXMethodDecl>(FD)) {
    return "it is a member function";
  }
  if (FD->isOverloadedOperator() || FD->getLiteralIdentifier() != nullptr) {
    return "it is an operator";
  }
  if (FD->getTemplatedKind() != clang::FunctionDecl::TK_NonTemplate || FD->isDependentContext()) {
    return "it is a template";
  }
  if (FD->isExternC()) {
    return "it is extern \"C\"";
  }
  if (!S.Opts.WholeProgram && FD->isExternallyVisible()) {
    return "it has external linkage and the translation unit is not the whole program";
  }
  const clang::FunctionDecl *Def = FD->getDefinition();
  if (Def == nullptr || !Def->doesThisDeclarationHaveABody() || !S.inMainFile(Def)) {
    return "its definition is not in the main file";
  }
  for (const clang::FunctionDecl *R : FD->redecls()) {
    if (!S.inMainFile(R) || !S.inMainFile(R->getLocation())) {
      return "it is declared outside the main file";
    }
  }
  if (Calls.escapes(FD)) {
    return "it is named other than in a direct call (its address may be taken)";
  }
  for (const clang::NamedDecl *Other : FD->getDeclContext()->getRedeclContext()->lookup(FD->getDeclName())) {
    const auto *OF = llvm::dyn_cast<clang::FunctionDecl>(Other->getUnderlyingDecl());
    if (OF == nullptr || OF->getCanonicalDecl() != FD->getCanonicalDecl()) {
      return "its name is overloaded";
    }
  }
  return std::nullopt;
}

// The parameter at index I of every declaration of FD (the definition
// included), in redeclaration order.
inline std::vector<const clang::ParmVarDecl *> paramsAt(const clang::FunctionDecl *FD, unsigned I) {
  std::vector<const clang::ParmVarDecl *> Out;
  for (const clang::FunctionDecl *R : FD->redecls()) {
    if (I < R->getNumParams()) {
      Out.push_back(R->getParamDecl(I));
    }
  }
  return Out;
}

// The pointer TypeLoc of a parameter written as `T *p` (with no qualifier on
// the pointer itself, no parentheses, no typedef of the pointer type).
inline std::optional<clang::PointerTypeLoc> writtenPointer(const clang::ParmVarDecl *P) {
  const clang::TypeSourceInfo *TSI = P->getTypeSourceInfo();
  if (TSI == nullptr) {
    return std::nullopt;
  }
  const clang::TypeLoc TL = TSI->getTypeLoc();
  if (auto PTL = TL.getAs<clang::PointerTypeLoc>()) {
    return PTL;
  }
  return std::nullopt;
}

// Edits applied all together or not at all: each is checked to lie in the
// main file outside macros before any is made.
class Edits {
public:
  explicit Edits(Session &S) : S(S) {}

  // Replaces a character range; false (and the list is spoiled) when the
  // range is not editable.
  bool replace(clang::CharSourceRange R, const std::string &Text) {
    if (R.isInvalid() || !R.getBegin().isFileID() || !R.getEnd().isFileID() ||
        !S.SM.isInMainFile(R.getBegin()) || !S.SM.isInMainFile(R.getEnd()) ||
        S.SM.getFileOffset(R.getBegin()) > S.SM.getFileOffset(R.getEnd())) {
      Bad = true;
      return false;
    }
    List.emplace_back(R, Text);
    return true;
  }
  // Replaces a token range.
  bool replaceTokens(clang::SourceRange TR, const std::string &Text) {
    const clang::CharSourceRange R = S.fileRange(TR);
    if (R.isInvalid()) {
      Bad = true;
      return false;
    }
    return replace(R, Text);
  }
  // Deletes the text from Begin up to (not including) End.
  bool erase(clang::SourceLocation Begin, clang::SourceLocation End) {
    return replace(clang::CharSourceRange::getCharRange(Begin, End), "");
  }
  void append(const Edits &Other) {
    List.insert(List.end(), Other.List.begin(), Other.List.end());
    Bad = Bad || Other.Bad;
  }
  [[nodiscard]] bool ok() const { return !Bad; }

  // Applies every edit; false when an edit was refused (overlap).
  bool apply() {
    if (Bad) {
      return false;
    }
    bool All = true;
    for (const auto &[R, Text] : List) {
      All = S.replace(R, Text) && All;
    }
    return All;
  }

private:
  Session &S;
  std::vector<std::pair<clang::CharSourceRange, std::string>> List;
  bool Bad = false;
};

// The parent of an expression, skipping parentheses; Child is set to the
// node directly below the returned parent.
inline const clang::Stmt *parentSkippingParens(const Session &S, const clang::Stmt *E,
                                               const clang::Stmt *&Child) {
  Child = E;
  const clang::Stmt *P = S.parentStmt(E);
  while (P != nullptr && llvm::isa<clang::ParenExpr>(P)) {
    Child = P;
    P = S.parentStmt(P);
  }
  return P;
}

// The node consuming the value of a pointer variable reference: the parent
// above parentheses and the lvalue-to-rvalue conversion, or null when the
// reference is not read as a value. Child is the node below it.
inline const clang::Stmt *valueConsumer(const Session &S, const clang::DeclRefExpr *Ref,
                                        const clang::Stmt *&Child) {
  const clang::Stmt *P = parentSkippingParens(S, Ref, Child);
  const auto *ICE = llvm::dyn_cast_or_null<clang::ImplicitCastExpr>(P);
  if (ICE == nullptr || ICE->getCastKind() != clang::CK_LValueToRValue) {
    return nullptr;
  }
  P = parentSkippingParens(S, ICE, Child);
  // A qualification conversion (`T *` to `const T *`, as for the object of
  // a const member function called through `->`) keeps the same pointer.
  while (const auto *NoOp = llvm::dyn_cast_or_null<clang::ImplicitCastExpr>(P)) {
    if (NoOp->getCastKind() != clang::CK_NoOp) {
      break;
    }
    P = parentSkippingParens(S, NoOp, Child);
  }
  return P;
}

// The location of the first token of the type in a declaration: after the
// storage class and the other specifiers that do not belong to the type.
// Invalid when the declaration begins with something else the tool does not
// model (an attribute).
inline clang::SourceLocation typeStart(const Session &S, const clang::DeclaratorDecl *D) {
  static const std::set<std::string> Skip = {"static",   "constexpr", "constinit",   "inline",
                                             "register", "mutable",   "thread_local"};
  clang::SourceLocation Loc = D->getBeginLoc();
  const clang::SourceLocation Name = D->getLocation();
  if (!S.inMainFile(Loc) || !S.inMainFile(Name)) {
    return {};
  }
  while (S.SM.getFileOffset(Loc) < S.SM.getFileOffset(Name)) {
    clang::Token Tok;
    if (clang::Lexer::getRawToken(Loc, Tok, S.SM, S.LO, /*IgnoreWhiteSpace=*/true)) {
      return {};
    }
    if (Tok.is(clang::tok::l_square) ||
        (Tok.is(clang::tok::raw_identifier) &&
         (Tok.getRawIdentifier() == "__attribute__" || Tok.getRawIdentifier() == "alignas"))) {
      return {};
    }
    if (!Tok.is(clang::tok::raw_identifier) || !Skip.contains(Tok.getRawIdentifier().str())) {
      return Tok.getLocation();
    }
    Loc = Tok.getEndLoc();
  }
  return {};
}

// Whether the text between two locations of the main file is only blanks.
inline bool blankBetween(const Session &S, clang::SourceLocation A, clang::SourceLocation B) {
  const llvm::StringRef Buf = S.SM.getBufferData(S.SM.getMainFileID());
  const unsigned From = S.SM.getFileOffset(A);
  const unsigned To = S.SM.getFileOffset(B);
  return From <= To && Buf.substr(From, To - From).trim(" \t").empty();
}

// Adds the deletion of a whole expression statement `e;` to the edit list:
// its line when nothing else is on it, else the statement text alone.
inline void eraseStatement(const Session &S, Edits &E, const clang::Stmt *St) {
  const clang::CharSourceRange R = S.fileRange(St->getSourceRange());
  if (R.isInvalid()) {
    E.replace({}, "");
    return;
  }
  clang::Token Semi;
  const clang::SourceLocation AfterEnd = R.getEnd();
  if (clang::Lexer::getRawToken(AfterEnd, Semi, S.SM, S.LO, /*IgnoreWhiteSpace=*/true) ||
      !Semi.is(clang::tok::semi)) {
    E.replace({}, "");
    return;
  }
  clang::SourceLocation Begin = R.getBegin();
  clang::SourceLocation End = Semi.getEndLoc();
  const llvm::StringRef Buf = S.SM.getBufferData(S.SM.getMainFileID());
  const unsigned B = S.SM.getFileOffset(Begin);
  const unsigned EOff = S.SM.getFileOffset(End);
  const size_t LineStart = Buf.rfind('\n', B) == llvm::StringRef::npos ? 0 : Buf.rfind('\n', B) + 1;
  const size_t LineEnd = Buf.find('\n', EOff);
  if (LineEnd != llvm::StringRef::npos && Buf.substr(LineStart, B - LineStart).trim(" \t").empty() &&
      Buf.substr(EOff, LineEnd - EOff).trim(" \t").empty()) {
    Begin = Begin.getLocWithOffset(-static_cast<int>(B - LineStart));
    End = End.getLocWithOffset(static_cast<int>(LineEnd + 1 - EOff));
  }
  E.erase(Begin, End);
}

// Whether the main file declares a replacement of a global allocation or
// deallocation function: then allocating and freeing are observable.
inline bool replacesGlobalAllocation(const Session &S) {
  const auto Replaces = [&](const clang::Decl *D) {
    const auto *FD = llvm::dyn_cast<clang::FunctionDecl>(D);
    if (FD == nullptr || !S.inMainFile(FD)) {
      return false;
    }
    const clang::OverloadedOperatorKind K = FD->getOverloadedOperator();
    return K == clang::OO_New || K == clang::OO_Delete || K == clang::OO_Array_New ||
           K == clang::OO_Array_Delete;
  };
  return std::ranges::any_of(S.Ctx.getTranslationUnitDecl()->decls(), Replaces);
}

// Whether the main file contains a try block (a handler that could catch an
// exception and so make stack unwinding observable).
class TryFinder : public clang::RecursiveASTVisitor<TryFinder> {
public:
  explicit TryFinder(const Session &S) : S(S) { TraverseDecl(S.Ctx.getTranslationUnitDecl()); }
  [[nodiscard]] bool found() const { return Found; }
  bool VisitCXXTryStmt(clang::CXXTryStmt *T) {
    if (S.SM.isInMainFile(S.SM.getExpansionLoc(T->getBeginLoc()))) {
      Found = true;
    }
    return true;
  }

private:
  const Session &S;
  bool Found = false;
};

// Whether a spelled type is usable as written anywhere in the file (an
// entity of an anonymous namespace spells as "(anonymous namespace)::").
inline bool usableSpelling(const std::string &T) { return T.find('(') == std::string::npos; }

} // namespace cxxr::ptr
