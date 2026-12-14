// Shared machinery of the cxx-regularize passes: the per-file session a
// pass edits through, the pass registry, the splicing rebuilder and the
// spelling of types in regular C++ (docs/bijection.md section 3).
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#pragma once

#include "clang/AST/ASTContext.h"
#include "clang/AST/Decl.h"
#include "clang/AST/Expr.h"
#include "clang/AST/Stmt.h"
#include "clang/Basic/SourceLocation.h"
#include "clang/Basic/SourceManager.h"
#include "clang/Rewrite/Core/Rewriter.h"
#include "llvm/ADT/StringRef.h"

#include <cstdint>
#include <functional>
#include <map>
#include <optional>
#include <string>
#include <utility>
#include <vector>

namespace cxxr {

// Options shared by every pass.
struct Options {
  // The translation unit is the whole program (a single file with its
  // `main`), so every call of every function is visible. Passes that change
  // a function's signature require it for functions with external linkage.
  bool WholeProgram = false;
};

// A finding: a construct of the pass's concern that it did not rewrite.
struct Finding {
  std::string File;
  unsigned Line = 0;
  unsigned Col = 0;
  std::string Rule;
  std::string Message;
};

// One pass over one main file: the edits it makes and what it refuses.
class Session {
public:
  Session(clang::ASTContext &Ctx, clang::Rewriter &R, const std::string &PassName, const Options &Opts);

  clang::ASTContext &Ctx;
  clang::SourceManager &SM;
  const clang::LangOptions &LO;
  const Options &Opts;

  // The rule id of this pass's findings: RW-CXX-<NAME>.
  [[nodiscard]] const std::string &rule() const { return Rule; }

  // Records a finding at Loc (its expansion location).
  void finding(clang::SourceLocation Loc, const std::string &Message);
  [[nodiscard]] const std::vector<Finding> &findings() const { return Findings; }

  // True when Loc is a file location (not inside a macro) in the main file.
  [[nodiscard]] bool inMainFile(clang::SourceLocation Loc) const;
  // True when the declaration is written in the main file.
  [[nodiscard]] bool inMainFile(const clang::Decl *D) const;

  // The file character range of a token range, or an invalid range when it
  // is not wholly written in the main file outside macro arguments.
  [[nodiscard]] clang::CharSourceRange fileRange(clang::SourceRange R) const;
  // The original text of a file character range.
  [[nodiscard]] std::string text(clang::CharSourceRange R) const;
  // The original text of a statement (its token range), or "" if unmappable.
  [[nodiscard]] std::string text(const clang::Stmt *S) const;
  [[nodiscard]] std::string text(clang::SourceRange R) const;

  // Edits. Each returns false (and records nothing) when the range cannot
  // be edited: in a macro, outside the main file, or overlapping an earlier
  // edit with different text. Every successful edit counts as one change.
  bool replace(clang::CharSourceRange R, const std::string &Text);
  bool replace(clang::SourceRange TR, const std::string &Text);
  bool insertBefore(clang::SourceLocation Loc, const std::string &Text);
  bool insertAfterToken(clang::SourceLocation TokenLoc, const std::string &Text);

  // Makes sure the main file includes "charybdis.hpp" first, inserting the
  // include at the top if it does not. Every pass that writes cb:: or a
  // std:: fixed-width name calls it.
  void ensureRuntime();
  [[nodiscard]] bool mainIncludesRuntime() const;

  [[nodiscard]] unsigned changes() const { return Changes; }

  // The parent of a statement or expression (first parent), or null.
  [[nodiscard]] const clang::Stmt *parentStmt(const clang::Stmt *S) const;
  // The nearest enclosing function declaration of a statement, or null.
  [[nodiscard]] const clang::FunctionDecl *enclosingFunction(const clang::Stmt *S) const;

private:
  clang::Rewriter &R;
  std::string Rule;
  std::vector<Finding> Findings;
  unsigned Changes = 0;
  bool RuntimeEnsured = false;
  // Edited ranges of the main file: begin offset -> (end offset, text).
  std::map<unsigned, std::pair<unsigned, std::string>> Edits;
  bool claim(unsigned Begin, unsigned End, const std::string &Text, bool &Duplicate);
};

// The pass registry. Each pass file registers itself with a static
// RegisterPass object.
struct PassInfo {
  std::string Name;
  std::string Summary;
  std::function<void(Session &)> Run;
};
std::vector<PassInfo> &passes();
struct RegisterPass {
  RegisterPass(const char *Name, const char *Summary, void (*Run)(Session &));
};

// Rebuilds the text of a statement from its source, replacing the nodes an
// override rewrites. Children are spliced into the parent's text by their
// file ranges, so everything the override does not touch keeps its original
// spelling, comments included.
class Rebuilder {
public:
  // Returns the new text of a node, or nullopt to keep it (and look inside).
  using Override = std::function<std::optional<std::string>(const clang::Stmt *, Rebuilder &)>;

  // Nodes kept verbatim and not looked into (unevaluated operands,
  // constant expressions...).
  using Predicate = std::function<bool(const clang::Stmt *)>;

  Rebuilder(Session &S, Override O, Predicate Opaque = nullptr)
      : S(S), O(std::move(O)), Opaque(std::move(Opaque)) {}

  // The rebuilt text of a node, or nullopt when it is not writable (in a
  // macro) and something inside it would change; a finding is recorded
  // then, unless dry.
  std::optional<std::string> text(const clang::Stmt *Node);
  // The rebuilt text of an operand used as a function argument: parentheses
  // are dropped unless they enclose a comma operator.
  std::optional<std::string> arg(const clang::Expr *E);
  // Whether rebuilding the node would change anything.
  bool changes(const clang::Stmt *Node);
  // Findings recorded from inside an override go through here, so that a
  // dry run (changes()) records none.
  void finding(clang::SourceLocation Loc, const std::string &Message);
  [[nodiscard]] bool dry() const { return Dry; }
  // What an override returns when it would rewrite the node but a part it
  // needs is not writable (inside a macro): the node is then reported and
  // kept, and counts as a change its parents cannot make either.
  static const std::string &unwritable();
  static bool isUnwritable(const std::optional<std::string> &T) { return T && *T == unwritable(); }
  Session &session() { return S; }

  // Rebuilds Node and replaces its text in the file if anything changed.
  // Returns true when the file was edited.
  bool apply(const clang::Stmt *Node);

private:
  Session &S;
  Override O;
  Predicate Opaque;
  bool Dry = false;
  std::optional<std::string> splice(const clang::Stmt *Node, clang::CharSourceRange R);
};

// Calls F on every outermost piece of code of the main file that an
// expression rewrite edits as a whole: the body of each function not nested
// in another function's body, and each initializer of a namespace-scope
// variable or a field. Template patterns are included (their dependent
// nodes are for the caller to skip); instantiations are not.
void forEachTopLevelCode(Session &S, const std::function<void(const clang::Stmt *)> &F);

// True for nodes whose operands are not evaluated, or are constant
// expressions the program spells at compile time (case labels, array bounds,
// template arguments): sizeof, alignof, decltype, noexcept, typeid of a
// type, ConstantExpr.
bool isUnevaluatedOrConstant(const clang::Stmt *S);

// The children of a node as written in the source, in source order. Range
// for loops show only their range initializer and body; nulls are dropped.
std::vector<const clang::Stmt *> writtenChildren(const clang::Stmt *S);

// ---- Types and literals in regular C++ ------------------------------------

// The spelling of a type in regular C++: fixed-width integer names,
// std::size_t where the program names a size, qualified names of records
// and enumerations, allowed std templates with their arguments. nullopt when
// the type has no spelling the tool trusts (arrays, function types,
// closures, dependent types, `long long`).
std::optional<std::string> spellType(clang::QualType T, const clang::ASTContext &Ctx);

// Whether the type is or names std::size_t (through typedef sugar such as
// size_t or size_type).
bool namesSize(clang::QualType T);

// The integer types the arithmetic passes handle: the standard signed and
// unsigned types up to `long`, and `bool` / `char` as operands that promote.
bool isPlainInteger(clang::QualType T);

// An integer literal of type T with value V, in the spelling of
// docs/bijection.md section 4.3 (5, 5L, 5U, 5UL, 5UZ, std::uint8_t{5}),
// or nullopt when V does not fit T.
std::optional<std::string> spellLiteral(const llvm::APSInt &V, clang::QualType T,
                                        const clang::ASTContext &Ctx);

// The value of an integer literal, a character literal, a bool literal, or
// the negation of one, if E is one (after parentheses).
std::optional<llvm::APSInt> literalValue(const clang::Expr *E, const clang::ASTContext &Ctx);

// A C++ string literal holding exactly the given bytes.
std::string quoteBytes(llvm::StringRef Bytes);

// True when the expression may have an effect that matters for ordering:
// a call, an assignment, an increment, a volatile access, a `new` or
// `delete`, a throw.
bool hasEffects(const clang::Expr *E, const clang::ASTContext &Ctx);

// Every DeclRefExpr naming D under S.
std::vector<const clang::DeclRefExpr *> refsTo(const clang::Stmt *S, const clang::ValueDecl *D);

// True when the use of a variable is only a read of its value: the operand
// of an lvalue-to-rvalue conversion (through parentheses).
bool isPureRead(const clang::DeclRefExpr *Ref, const Session &S);

// True when the variable is written (assigned, incremented), has its address
// taken, is bound to a reference, or is captured by a lambda anywhere in S.
bool isModifiedOrEscapes(const clang::VarDecl *V, const clang::Stmt *Body, const Session &S);

} // namespace cxxr
