// Pass include: output through the runtime's cb::print / cb::println, and
// charybdis.hpp as the only header it provides (docs/cxx-passes.md).
//
// What it rewrites, and why each rewrite prints the same bytes:
//
// - `printf(fmt, args...)` with a literal format of only %d %i %u %ld %li
//   %lu %zu %s %c %%, `puts(s)`, `putchar(c)`, as statements whose value is
//   unused, and `std::cout << a << b ...` statements. Each becomes one
//   cb::print per piece, cb::println for the last value when the output
//   ends with exactly one "\n" after it. The piece for a directive prints
//   what printf prints: the argument converted to the directive's type
//   (%d of a char, short, bool or of an unsigned is `static_cast<
//   std::int32_t>(x)`: the value printf reads after the default promotions,
//   modulo 2^32 for a same-width unsigned, exactly what glibc prints). An
//   argument of another width is refused. %s takes a pointer to char (a
//   literal is printed as literal text, cut at its first NUL as printf
//   does); %c and putchar only a literal of a printable byte, written as
//   text, because cb::print of a char would pick the bool overload.
//   `std::cout << x` prints x converted to the parameter type of the
//   operator<< overload the call selected; bool prints 1/0, so it is
//   `static_cast<std::int32_t>(b)`; a char overload prints a character, so
//   only character literals are accepted; std::endl is "\n" (its flush is
//   implied: cb::print flushes after every call).
// - Evaluation order. printf evaluates every argument before it prints
//   anything; the split form prints between them. That is the same output
//   when no argument has an effect (a pure read is not changed by printing).
//   With exactly one argument with effects, that argument is evaluated
//   first (in a `const T tN = arg;` hoisted into a new block, unless it is
//   already printed first), and every other argument may read only
//   literals, constants and automatic locals of the function that the
//   effectful argument does not name and whose address never escapes, so
//   no order of evaluation could make them read something else. More than
//   one argument with effects: refused. `<<` is sequenced left to right
//   (C++17), so a cout chain splits exactly, effects included.
// - Temporaries. An argument's temporaries now die at the end of its own
//   print statement, earlier than before. That is unobservable only for
//   std::string, std::string_view and allocators; any other temporary with
//   a destructor is refused.
// - Buffering. printf and a synchronised std::cout write into stdout's
//   buffer; cb::print writes into the same buffer and flushes it. Both
//   orders of bytes are the same, and every byte reaches the file when the
//   program ends normally (return from main, exit). They differ only when
//   the process ends without flushing stdio: abort, _Exit, quick_exit,
//   std::terminate, raise/kill, assert, an exception that is never caught,
//   or when something writes to fd 1 bypassing the buffer (write, system,
//   fork, exec) or changes the buffering (setvbuf, setbuf,
//   sync_with_stdio). A translation unit that contains any of them (a
//   throw, a call of one of those functions, or a call of a library
//   function that throws on a valid program: at, value, substr, positional
//   string members, resize/reserve, std::get of a variant, the sto*
//   conversions, std::function's call, a sized container constructor with
//   a non-constant size, `new T[n]` with non-constant n, dynamic_cast to a
//   reference, typeid) keeps all its output calls, with one finding. An
//   allocation failure is resource exhaustion, outside the law, as a stack
//   overflow is. Without --whole-program the rest of the program is not
//   visible, so nothing is rewritten.
// - Format state. A cout chain prints in the stream's current format; it
//   is rewritten only when no manipulator or member of std::cout can have
//   changed it (no manipulator but std::endl / std::flush / std::ends, no
//   use of std::cout outside output statements).
// - Headers. Once the file includes charybdis.hpp (first, as it requires),
//   `#include <h>` for a header charybdis.hpp includes is removed: the
//   declarations are the same, and standard headers do not depend on their
//   order. The C headers <stdio.h>, <stdint.h> and <stddef.h> are the ones
//   <cstdio>, <cstdint> and <cstddef> include (libstdc++ has no wrapper for
//   them); <stdlib.h> is a wrapper that adds overloads of abs to the global
//   namespace, so it is kept. <iostream> is removed when no reference to an
//   iostream declaration remains outside the statements this run rewrote.
//   Every other header is kept and reported.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"

#include "clang/AST/ExprCXX.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/AST/TypeLoc.h"
#include "clang/Lex/Lexer.h"
#include "llvm/Support/Path.h"

#include <algorithm>
#include <cstdint>
#include <set>
#include <string>
#include <utility>
#include <vector>

using namespace clang;

namespace {

// ---- Helpers ----------------------------------------------------------------

// True when the declaration is in namespace std (or one nested in it).
bool inStd(const Decl *D) {
  for (const DeclContext *DC = D->getDeclContext(); DC != nullptr; DC = DC->getParent()) {
    if (const auto *NS = dyn_cast<NamespaceDecl>(DC)) {
      if (NS->getName() == "std" && NS->getParent()->getRedeclContext()->isTranslationUnit()) {
        return true;
      }
    }
  }
  return false;
}

bool inSystem(const SourceManager &SM, SourceLocation Loc) {
  return Loc.isValid() && SM.isInSystemHeader(SM.getExpansionLoc(Loc));
}

// True when Loc is in charybdis.hpp, the runtime.
bool inRuntime(const SourceManager &SM, SourceLocation Loc) {
  if (Loc.isInvalid()) {
    return false;
  }
  const SourceLocation E = SM.getExpansionLoc(Loc);
  return !SM.isInMainFile(E) && llvm::sys::path::filename(SM.getFilename(E)) == "charybdis.hpp";
}

std::string declName(const NamedDecl *D) {
  if (const IdentifierInfo *II = D->getIdentifier()) {
    return II->getName().str();
  }
  return D->getNameAsString();
}

// The std record a type names (through sugar and references), if any.
const CXXRecordDecl *stdRecord(QualType T) {
  const auto *RD = T.getNonReferenceType()->getAsCXXRecordDecl();
  if (RD == nullptr || !inStd(RD)) {
    return nullptr;
  }
  return RD;
}

bool isStdNamed(QualType T, llvm::StringRef Name) {
  const CXXRecordDecl *RD = stdRecord(T);
  return RD != nullptr && RD->getName() == Name;
}

// A string or string view of char.
bool isCharString(QualType T) {
  const auto *Spec =
      dyn_cast_or_null<ClassTemplateSpecializationDecl>(T.getNonReferenceType()->getAsCXXRecordDecl());
  if (Spec == nullptr || !inStd(Spec)) {
    return false;
  }
  const llvm::StringRef N = Spec->getName();
  if (N != "basic_string" && N != "basic_string_view") {
    return false;
  }
  const TemplateArgumentList &Args = Spec->getTemplateArgs();
  return Args.size() > 0 && Args[0].getKind() == TemplateArgument::Type &&
         Args[0].getAsType()->isSpecificBuiltinType(BuiltinType::Char_S);
}

// A pointer to (const) plain char, or an array of plain char.
bool isCharPointerOrArray(QualType T) {
  QualType P;
  if (const auto *PT = T->getAs<PointerType>()) {
    P = PT->getPointeeType();
  } else if (const auto *AT = T->getAsArrayTypeUnsafe()) {
    P = AT->getElementType();
  } else {
    return false;
  }
  return !P.isVolatileQualified() && P->isSpecificBuiltinType(BuiltinType::Char_S);
}

// `static_cast<T>(E)`.
std::string castTo(const std::string &T, const std::string &E) {
  std::string Out = "static_cast<";
  Out.append(T).append(">(").append(E).append(")");
  return Out;
}

// The operand as written, without parentheses (kept around a comma).
const Expr *unparen(const Expr *E) {
  while (const auto *P = dyn_cast<ParenExpr>(E)) {
    const auto *BO = dyn_cast<BinaryOperator>(P->getSubExpr()->IgnoreImplicit());
    if (BO != nullptr && BO->getOpcode() == BO_Comma) {
      break;
    }
    E = P->getSubExpr();
  }
  return E;
}

// A temporary whose destruction at an earlier point could be observed: any
// with a destructor, except strings, string views and allocators.
bool hasObservableTemporary(const Stmt *S) {
  if (S == nullptr || isa<LambdaExpr>(S)) {
    return false;
  }
  if (const auto *BT = dyn_cast<CXXBindTemporaryExpr>(S)) {
    const QualType T = BT->getType();
    if (!isCharString(T) && !isStdNamed(T, "allocator")) {
      return true;
    }
  }
  return std::ranges::any_of(S->children(), [](const Stmt *C) { return hasObservableTemporary(C); });
}

// A const, non-throwing member function of a std class: an observer such as
// size(), empty() or a const operator[]. It reads and has no effect.
bool isStdObserver(const CXXMethodDecl *MD) {
  if (MD == nullptr || !MD->isConst() || !inStd(MD->getParent())) {
    return false;
  }
  const auto *FPT = MD->getType()->getAs<FunctionProtoType>();
  return FPT != nullptr && FPT->isNothrow();
}

const CXXMethodDecl *calledMethod(const Expr *E) {
  if (const auto *MC = dyn_cast<CXXMemberCallExpr>(E)) {
    return MC->getMethodDecl();
  }
  if (const auto *OC = dyn_cast<CXXOperatorCallExpr>(E)) {
    return dyn_cast_or_null<CXXMethodDecl>(OC->getDirectCallee());
  }
  return nullptr;
}

// Whether evaluating E can have an effect another argument could observe:
// cxxr::hasEffects, except that std observers are reads.
bool effectful(const Expr *E, const ASTContext &Ctx) {
  if (!cxxr::hasEffects(E, Ctx)) {
    return false;
  }
  if (isStdObserver(calledMethod(E))) {
    return std::ranges::any_of(E->children(), [&](const Stmt *C) {
      const auto *CE = dyn_cast_or_null<Expr>(C);
      return CE != nullptr && effectful(CE, Ctx);
    });
  }
  if (isa<CallExpr, CXXConstructExpr, CXXNewExpr, CXXDeleteExpr, CXXThrowExpr, StmtExpr>(E)) {
    return true;
  }
  if (const auto *BO = dyn_cast<BinaryOperator>(E); BO != nullptr && BO->isAssignmentOp()) {
    return true;
  }
  if (const auto *UO = dyn_cast<UnaryOperator>(E); UO != nullptr && UO->isIncrementDecrementOp()) {
    return true;
  }
  if (E->getType().isVolatileQualified()) {
    return true;
  }
  bool Child = false;
  bool AnyExprChild = false;
  for (const Stmt *C : E->children()) {
    if (const auto *CE = dyn_cast_or_null<Expr>(C)) {
      AnyExprChild = true;
      if (effectful(CE, Ctx)) {
        Child = true;
      }
    }
  }
  // An effect cxxr::hasEffects sees in a node of no kind above, with no
  // effectful child: keep it an effect.
  return Child || !AnyExprChild;
}

// The leading whitespace of the line holding Loc.
std::string lineIndent(const SourceManager &SM, SourceLocation Loc) {
  const llvm::StringRef Buf = SM.getBufferData(SM.getFileID(Loc));
  const unsigned Off = SM.getFileOffset(Loc);
  const size_t Start = Buf.rfind('\n', Off == 0 ? 0 : Off - 1);
  const size_t LineStart = (Start == llvm::StringRef::npos || Off == 0) ? 0 : Start + 1;
  std::string Out;
  for (size_t I = LineStart; I < Buf.size() && (Buf[I] == ' ' || Buf[I] == '\t'); ++I) {
    Out += Buf[I];
  }
  return Out;
}

// Whether only whitespace precedes Loc on its line.
bool atLineStart(const SourceManager &SM, SourceLocation Loc) {
  const llvm::StringRef Buf = SM.getBufferData(SM.getFileID(Loc));
  for (unsigned Off = SM.getFileOffset(Loc); Off > 0 && Buf[Off - 1] != '\n'; --Off) {
    if (Buf[Off - 1] != ' ' && Buf[Off - 1] != '\t') {
      return false;
    }
  }
  return true;
}

// ---- Pieces of output -----------------------------------------------------

struct Piece {
  bool Lit = false;
  std::string Text; // the bytes of a literal piece, the C++ text of a value
};

// The print statements for the pieces: adjacent literals merged, the last
// value printed with cb::println when only "\n" follows it.
std::vector<std::string> printStatements(const std::vector<Piece> &In) {
  std::vector<Piece> Ps;
  for (const Piece &P : In) {
    if (P.Lit && P.Text.empty()) {
      continue;
    }
    if (P.Lit && !Ps.empty() && Ps.back().Lit) {
      Ps.back().Text += P.Text;
      continue;
    }
    Ps.push_back(P);
  }
  bool Ln = false;
  if (!Ps.empty() && Ps.back().Lit && Ps.back().Text.ends_with('\n')) {
    std::string Rest = Ps.back().Text.substr(0, Ps.back().Text.size() - 1);
    if (!Rest.empty()) {
      Ps.back().Text = std::move(Rest);
      Ln = true;
    } else if (Ps.size() >= 2) {
      Ps.pop_back();
      Ln = true;
    }
  }
  std::vector<std::string> Out;
  for (size_t I = 0; I < Ps.size(); ++I) {
    const std::string Arg = Ps[I].Lit ? cxxr::quoteBytes(Ps[I].Text) : Ps[I].Text;
    Out.push_back(std::string(Ln && I + 1 == Ps.size() ? "cb::println(" : "cb::print(") + Arg + ");");
  }
  return Out;
}

// ---- The pass ---------------------------------------------------------------

// Functions whose call can end the process without flushing stdio, write
// around stdout's buffer, or change its buffering.
const std::set<std::string> &hazardFunctions() {
  static const std::set<std::string> Names = {"abort",
                                              "_Exit",
                                              "_exit",
                                              "quick_exit",
                                              "terminate",
                                              "raise",
                                              "kill",
                                              "__assert_fail",
                                              "__assert_perror_fail",
                                              "__assert",
                                              "__builtin_trap",
                                              "__builtin_abort",
                                              "setvbuf",
                                              "setbuf",
                                              "setbuffer",
                                              "setlinebuf",
                                              "sync_with_stdio",
                                              "write",
                                              "fork",
                                              "vfork",
                                              "system",
                                              "popen",
                                              "execl",
                                              "execlp",
                                              "execle",
                                              "execv",
                                              "execvp",
                                              "execvpe",
                                              "execve",
                                              "posix_spawn",
                                              "posix_spawnp",
                                              "freopen",
                                              "fclose",
                                              "dup",
                                              "dup2",
                                              "pthread_exit",
                                              "longjmp",
                                              "siglongjmp",
                                              "rethrow_exception"};
  return Names;
}

// Members of std classes that throw on some valid program.
const std::set<std::string> &throwingMembers() {
  static const std::set<std::string> Names = {"at", "value", "substr", "resize", "reserve"};
  return Names;
}

// Members of std::basic_string that throw std::out_of_range when their
// first (position) argument is past the end.
const std::set<std::string> &positionalMembers() {
  static const std::set<std::string> Names = {"erase", "insert", "replace", "compare",
                                              "copy",  "append", "assign"};
  return Names;
}

const std::set<std::string> &throwingStdFunctions() {
  static const std::set<std::string> Names = {"stoi", "stol", "stoll", "stoul",    "stoull",
                                              "stof", "stod", "stold", "any_cast", "visit"};
  return Names;
}

// Finds what makes the translation unit end abnormally or write around the
// buffer of stdout (the first one, for the finding).
class HazardVisitor : public RecursiveASTVisitor<HazardVisitor> {
public:
  explicit HazardVisitor(const cxxr::Session &S) : S(S) {}

  [[nodiscard]] bool shouldVisitTemplateInstantiations() const { return true; }

  SourceLocation Where;
  std::string What;

  bool VisitCXXThrowExpr(CXXThrowExpr *E) {
    note(E->getBeginLoc(), "throw");
    return true;
  }

  bool VisitDeclRefExpr(DeclRefExpr *E) {
    if (const auto *FD = dyn_cast<FunctionDecl>(E->getDecl())) {
      function(FD, E->getBeginLoc());
    }
    return true;
  }

  bool VisitUnresolvedLookupExpr(UnresolvedLookupExpr *E) {
    const std::string N = E->getName().getAsString();
    if (hazardFunctions().contains(N) || throwingStdFunctions().contains(N) || N == "get") {
      note(E->getBeginLoc(), N);
    }
    return true;
  }

  bool VisitCXXDependentScopeMemberExpr(CXXDependentScopeMemberExpr *E) {
    const std::string N = E->getMember().getAsString();
    if (throwingMembers().contains(N) || positionalMembers().contains(N)) {
      note(E->getBeginLoc(), N);
    }
    return true;
  }

  bool VisitUnresolvedMemberExpr(UnresolvedMemberExpr *E) {
    const std::string N = E->getName().getAsString();
    if (throwingMembers().contains(N) || positionalMembers().contains(N)) {
      note(E->getBeginLoc(), N);
    }
    return true;
  }

  bool VisitMemberExpr(MemberExpr *E) {
    if (const auto *FD = dyn_cast<FunctionDecl>(E->getMemberDecl())) {
      function(FD, E->getBeginLoc());
    }
    return true;
  }

  bool VisitCallExpr(CallExpr *E) {
    const FunctionDecl *FD = E->getDirectCallee();
    if (FD != nullptr && !isa<CXXMethodDecl>(FD) && inStd(FD) && declName(FD) == "get") {
      for (const Expr *A : E->arguments()) {
        if (isStdNamed(A->getType(), "variant")) {
          note(E->getBeginLoc(), "std::get");
        }
      }
    }
    if (const CXXMethodDecl *MD = calledMethod(E); MD != nullptr && inStd(MD->getParent()) &&
                                                   MD->getParent()->getName() == "function" &&
                                                   MD->getOverloadedOperator() == OO_Call) {
      note(E->getBeginLoc(), "std::function call");
    }
    return true;
  }

  bool VisitCXXConstructExpr(CXXConstructExpr *E) {
    const CXXConstructorDecl *CD = E->getConstructor();
    if (CD == nullptr || !inStd(CD->getParent())) {
      return true;
    }
    for (unsigned I = 0; I < E->getNumArgs() && I < CD->getNumParams(); ++I) {
      const QualType PT = CD->getParamDecl(I)->getType().getCanonicalType();
      if (!PT->isIntegerType() || PT->isBooleanType() || PT->isAnyCharacterType()) {
        continue;
      }
      const Expr *A = E->getArg(I);
      if (isa<CXXDefaultArgExpr>(A)) {
        continue;
      }
      Expr::EvalResult R;
      if (!A->EvaluateAsInt(R, S.Ctx) || R.Val.getInt().isNegative() || R.Val.getInt().getActiveBits() > 30) {
        note(E->getBeginLoc(), CD->getParent()->getName().str() + " constructor with a size");
      }
    }
    return true;
  }

  bool VisitCXXNewExpr(CXXNewExpr *E) {
    if (E->isArray()) {
      const std::optional<Expr *> Size = E->getArraySize();
      Expr::EvalResult R;
      if (Size && *Size != nullptr && !(*Size)->isValueDependent() && !(*Size)->EvaluateAsInt(R, S.Ctx)) {
        note(E->getBeginLoc(), "new[] of a computed size");
      }
    }
    return true;
  }

  bool VisitCXXDynamicCastExpr(CXXDynamicCastExpr *E) {
    if (E->getTypeAsWritten()->isReferenceType()) {
      note(E->getBeginLoc(), "dynamic_cast to a reference");
    }
    return true;
  }

  bool VisitCXXTypeidExpr(CXXTypeidExpr *E) {
    if (E->isPotentiallyEvaluated()) {
      note(E->getBeginLoc(), "typeid");
    }
    return true;
  }

private:
  const cxxr::Session &S;

  void note(SourceLocation Loc, const std::string &W) {
    if (Where.isValid() || Loc.isInvalid() || inSystem(S.SM, Loc) || inRuntime(S.SM, Loc)) {
      return;
    }
    Where = Loc;
    What = W;
  }

  void function(const FunctionDecl *FD, SourceLocation Loc) {
    const std::string N = declName(FD);
    // cb::abort, written by the program, ends it as abort does; the runtime's
    // own calls are reached only where the original is undefined.
    const bool Lib =
        inSystem(S.SM, FD->getLocation()) || inRuntime(S.SM, FD->getLocation()) || FD->getBuiltinID() != 0;
    if (hazardFunctions().contains(N) && (Lib || !FD->isDefined())) {
      note(Loc, N);
      return;
    }
    if (const auto *MD = dyn_cast<CXXMethodDecl>(FD); MD != nullptr && inStd(MD->getParent())) {
      if (throwingMembers().contains(N)) {
        note(Loc, MD->getParent()->getName().str() + "::" + N);
        return;
      }
      if (positionalMembers().contains(N) && isCharString(QualType(MD->getParent()->getTypeForDecl(), 0)) &&
          MD->getNumParams() > 0) {
        const QualType P0 = MD->getParamDecl(0)->getType().getCanonicalType();
        if (P0->isIntegerType() && !P0->isAnyCharacterType()) {
          note(Loc, "basic_string::" + N);
        }
      }
      return;
    }
    if (inStd(FD) && throwingStdFunctions().contains(N)) {
      note(Loc, "std::" + N);
    }
  }
};

// One output statement found in the main file.
struct Output {
  const Stmt *Node = nullptr; // the statement (the call, or its ExprWithCleanups)
  const Expr *Call = nullptr;
  bool InCompound = false;
  enum Kind : std::uint8_t { Printf, Puts, Putchar, Cout } K = Printf;
};

class Include {
public:
  explicit Include(cxxr::Session &S) : S(S) {}

  void run() {
    collect();
    bool Allowed = true;
    if (!S.Opts.WholeProgram) {
      if (!Outputs.empty()) {
        S.finding(Outputs.front().Call->getBeginLoc(),
                  "output calls kept: without --whole-program the rest of the program may end abnormally and "
                  "lose output that stdio still buffers");
      }
      Allowed = false;
    } else if (!Outputs.empty()) {
      HazardVisitor H(S);
      H.TraverseDecl(S.Ctx.getTranslationUnitDecl());
      if (H.Where.isValid()) {
        S.finding(H.Where, "output calls kept: the program can end without flushing stdout or write around "
                           "its buffer (" +
                               H.What + ")");
        Allowed = false;
      }
    }
    if (Allowed) {
      if (CoutStateWhere.isValid()) {
        S.finding(CoutStateWhere,
                  "std::cout output kept: its format state may change (" + CoutStateWhat + ")");
      }
      for (const Output &O : Outputs) {
        rewrite(O);
      }
    }
    headers();
  }

private:
  cxxr::Session &S;
  std::vector<Output> Outputs;
  // Where std::cout's format state may change, if anywhere.
  SourceLocation CoutStateWhere;
  std::string CoutStateWhat;
  // File offsets of the statements this run rewrote.
  std::vector<std::pair<unsigned, unsigned>> Rewritten;
  bool Wrote = false;
  unsigned NextTemp = 0;
  std::set<std::string> Identifiers;

  // ---- Collection ----

  class Collector : public RecursiveASTVisitor<Collector> {
  public:
    explicit Collector(Include &P) : P(P) {}
    bool VisitCallExpr(CallExpr *E) {
      P.visitCall(E);
      return true;
    }
    bool VisitDeclRefExpr(DeclRefExpr *E) {
      P.visitStreamRef(E);
      return true;
    }

  private:
    Include &P;
  };

  void collect() {
    Collector C(*this);
    C.TraverseDecl(S.Ctx.getTranslationUnitDecl());
    std::ranges::sort(Outputs, [&](const Output &A, const Output &B) {
      return S.SM.isBeforeInTranslationUnit(A.Call->getBeginLoc(), B.Call->getBeginLoc());
    });
  }

  // The statement a call is, if it is one: the node in a statement position
  // (through an ExprWithCleanups), and whether that position is a block.
  bool statementOf(const Expr *E, const Stmt *&Node, bool &InCompound) const {
    Node = E;
    const Stmt *P = S.parentStmt(E);
    if (P != nullptr && isa<ExprWithCleanups>(P)) {
      Node = P;
      P = S.parentStmt(P);
    }
    if (P == nullptr) {
      return false;
    }
    InCompound = isa<CompoundStmt>(P);
    if (InCompound) {
      return true;
    }
    if (const auto *If = dyn_cast<IfStmt>(P)) {
      return If->getThen() == Node || If->getElse() == Node;
    }
    if (const auto *W = dyn_cast<WhileStmt>(P)) {
      return W->getBody() == Node;
    }
    if (const auto *D = dyn_cast<DoStmt>(P)) {
      return D->getBody() == Node;
    }
    if (const auto *F = dyn_cast<ForStmt>(P)) {
      return F->getBody() == Node;
    }
    if (const auto *FR = dyn_cast<CXXForRangeStmt>(P)) {
      return FR->getBody() == Node;
    }
    if (isa<SwitchCase, LabelStmt>(P)) {
      const Stmt *Sub =
          isa<SwitchCase>(P) ? cast<SwitchCase>(P)->getSubStmt() : cast<LabelStmt>(P)->getSubStmt();
      if (Sub != Node) {
        return false;
      }
      // The statements after a label are its block's next statements: a
      // sequence needs no braces there.
      const Stmt *Up = P;
      while (Up != nullptr && isa<SwitchCase, LabelStmt>(Up)) {
        Up = S.parentStmt(Up);
      }
      InCompound = Up != nullptr && isa<CompoundStmt>(Up);
      return true;
    }
    return false;
  }

  void visitCall(const CallExpr *E) {
    if (!S.inMainFile(S.SM.getExpansionLoc(E->getBeginLoc()))) {
      return;
    }
    const FunctionDecl *FD = E->getDirectCallee();
    if (FD == nullptr || FD->getIdentifier() == nullptr || !inSystem(S.SM, FD->getLocation()) ||
        !FD->getDeclContext()->getRedeclContext()->isTranslationUnit()) {
      return;
    }
    const llvm::StringRef N = FD->getName();
    Output O;
    if (N == "printf") {
      O.K = Output::Printf;
    } else if (N == "puts") {
      O.K = Output::Puts;
    } else if (N == "putchar") {
      O.K = Output::Putchar;
    } else {
      return;
    }
    O.Call = E;
    if (!statementOf(E, O.Node, O.InCompound)) {
      S.finding(E->getBeginLoc(), N.str() + " kept: its value is used");
      return;
    }
    Outputs.push_back(O);
  }

  void stateChange(SourceLocation Loc, const std::string &What) {
    if (!CoutStateWhere.isValid()) {
      CoutStateWhere = Loc;
      CoutStateWhat = What;
    }
  }

  // A reference to std::cout, std::cerr or std::clog in the main file:
  // the head of an output statement, or a use that may change its state.
  void visitStreamRef(const DeclRefExpr *E) {
    const auto *VD = dyn_cast<VarDecl>(E->getDecl());
    if (VD == nullptr || !inStd(VD) || VD->getIdentifier() == nullptr) {
      return;
    }
    const llvm::StringRef N = VD->getName();
    if (N != "cout" && N != "cerr" && N != "clog") {
      return;
    }
    if (!S.SM.isInMainFile(S.SM.getExpansionLoc(E->getBeginLoc()))) {
      return;
    }
    const Expr *Cur = E;
    while (true) {
      const Stmt *P = S.parentStmt(Cur);
      while (P != nullptr && isa<ParenExpr, ImplicitCastExpr>(P)) {
        P = S.parentStmt(P);
      }
      const auto *Op = dyn_cast_or_null<CXXOperatorCallExpr>(P);
      if (Op == nullptr || Op->getOperator() != OO_LessLess || Op->getNumArgs() != 2 ||
          Op->getArg(0)->IgnoreParenImpCasts() != Cur) {
        break;
      }
      Cur = Op;
    }
    if (N != "cout") {
      if (Cur != E) {
        S.finding(E->getBeginLoc(), "std::" + N.str() + " output kept: stderr is not rewritten");
      }
      return;
    }
    Output O;
    O.K = Output::Cout;
    O.Call = Cur;
    if (Cur == E || !statementOf(Cur, O.Node, O.InCompound)) {
      stateChange(E->getBeginLoc(), "std::cout is used other than in an output statement");
      S.finding(E->getBeginLoc(), "std::cout use kept: not an output statement");
      return;
    }
    // Manipulators that change the state make every chain unsafe.
    for (const auto *Op = dyn_cast<CXXOperatorCallExpr>(Cur);
         Op != nullptr && Op->getOperator() == OO_LessLess && Op->getNumArgs() == 2;
         Op = dyn_cast<CXXOperatorCallExpr>(Op->getArg(0)->IgnoreParenImpCasts())) {
      const Expr *A = Op->getArg(1)->IgnoreParenImpCasts();
      if (const auto *DRE = dyn_cast<DeclRefExpr>(A)) {
        if (const auto *F = dyn_cast<FunctionDecl>(DRE->getDecl())) {
          const std::string M = declName(F);
          if (!inStd(F) || (M != "endl" && M != "flush" && M != "ends")) {
            stateChange(A->getBeginLoc(), (inStd(F) ? "std::" : "") + M);
          }
        }
      } else if (const CXXRecordDecl *RD = stdRecord(A->getType());
                 RD != nullptr && RD->getName().starts_with("_")) {
        // The result of std::setw, std::setprecision and the like.
        stateChange(A->getBeginLoc(), "a manipulator of <iomanip>");
      }
    }
    Outputs.push_back(O);
  }

  // ---- Rewriting ----

  // The text of an operand, or "" when it is not writable.
  std::string textOf(const Expr *E) const {
    const Expr *U = unparen(E);
    const CharSourceRange R = S.fileRange(U->getSourceRange());
    if (R.isInvalid()) {
      return {};
    }
    return S.text(R);
  }

  // The bytes of an ordinary string literal up to its first NUL (what the
  // C functions print of it), if E is one.
  static std::optional<std::string> literalBytes(const Expr *E) {
    const auto *SL = dyn_cast<StringLiteral>(E->IgnoreParenImpCasts());
    if (SL == nullptr || !SL->isOrdinary()) {
      return std::nullopt;
    }
    std::string B = SL->getString().str();
    if (const size_t Nul = B.find('\0'); Nul != std::string::npos) {
      B.resize(Nul);
    }
    return B;
  }

  // The byte a literal prints as a character (%c, putchar, cout of a char
  // literal), when it is printable.
  std::optional<std::string> charByte(const Expr *E) const {
    const std::optional<llvm::APSInt> V = cxxr::literalValue(E, S.Ctx);
    if (!V) {
      return std::nullopt;
    }
    const uint64_t B = V->extOrTrunc(64).getZExtValue() & 0xffU;
    if ((B >= 0x20 && B < 0x7f) || B == '\n' || B == '\t') {
      return std::string(1, static_cast<char>(B));
    }
    return std::nullopt;
  }

  static std::string kindName(Output::Kind K) {
    switch (K) {
    case Output::Printf:
      return "printf";
    case Output::Puts:
      return "puts";
    case Output::Putchar:
      return "putchar";
    case Output::Cout:
      return "std::cout output";
    }
    return {};
  }

  void rewrite(const Output &O) {
    const std::string Name = kindName(O.K);
    const SourceLocation Loc = O.Call->getBeginLoc();
    if (!O.Node->getBeginLoc().isFileID() || !O.Node->getEndLoc().isFileID()) {
      S.finding(Loc, Name + " kept: written inside a macro expansion");
      return;
    }
    if (hasObservableTemporary(O.Call)) {
      S.finding(Loc, Name + " kept: a temporary of an argument would be destroyed earlier");
      return;
    }
    std::vector<Piece> Pieces;
    std::string Hoist;
    std::string Why;
    bool Ok = false;
    switch (O.K) {
    case Output::Printf:
      Ok = printfPieces(cast<CallExpr>(O.Call), Pieces, Hoist, Why);
      break;
    case Output::Puts:
      Ok = putsPieces(cast<CallExpr>(O.Call), Pieces, Why);
      break;
    case Output::Putchar:
      Ok = putcharPieces(cast<CallExpr>(O.Call), Pieces, Why);
      break;
    case Output::Cout:
      if (CoutStateWhere.isValid()) {
        return;
      }
      Ok = coutPieces(O.Call, Pieces, Why);
      break;
    }
    if (!Ok) {
      S.finding(Loc, Name + " kept: " + Why);
      return;
    }
    const std::vector<std::string> Stmts = printStatements(Pieces);
    if (Stmts.empty()) {
      S.finding(Loc, Name + " kept: it prints nothing");
      return;
    }
    emit(O, Stmts, Hoist);
  }

  void emit(const Output &O, const std::vector<std::string> &Stmts, const std::string &Hoist) {
    const CharSourceRange R = S.fileRange(O.Node->getSourceRange());
    if (R.isInvalid()) {
      S.finding(O.Call->getBeginLoc(), "output kept: written inside a macro expansion");
      return;
    }
    Token Tok;
    if (Lexer::getRawToken(R.getEnd(), Tok, S.SM, S.LO, /*IgnoreWhiteSpace=*/true) || !Tok.is(tok::semi)) {
      S.finding(O.Call->getBeginLoc(), "output kept: the statement does not end with its own ';'");
      return;
    }
    CharSourceRange Whole = CharSourceRange::getCharRange(R.getBegin(), Tok.getEndLoc());
    std::string Ind = lineIndent(S.SM, R.getBegin());
    std::string Open = "{\n";
    if (!O.InCompound && (Stmts.size() > 1 || !Hoist.empty())) {
      // A block in place of a statement on its own line under its parent
      // (`if (c)` / `case 1:`): the brace goes on the parent's line.
      const llvm::StringRef Buf = S.SM.getBufferData(S.SM.getMainFileID());
      unsigned B = S.SM.getFileOffset(R.getBegin());
      bool Newline = false;
      while (B > 0 && (Buf[B - 1] == ' ' || Buf[B - 1] == '\t' || Buf[B - 1] == '\n')) {
        Newline = Newline || Buf[B - 1] == '\n';
        --B;
      }
      const size_t LineStart = Buf.rfind('\n', B == 0 ? 0 : B - 1);
      const llvm::StringRef Prev = Buf.slice(LineStart == llvm::StringRef::npos ? 0 : LineStart + 1, B);
      if (Newline && B > 0 && !Prev.contains("//") && !Prev.contains("*/")) {
        const SourceLocation BL =
            S.SM.getLocForStartOfFile(S.SM.getMainFileID()).getLocWithOffset(static_cast<int>(B));
        Whole = CharSourceRange::getCharRange(BL, Tok.getEndLoc());
        Ind = lineIndent(S.SM, BL);
        Open = " {\n";
      }
    }
    std::string Text;
    if (Stmts.size() == 1 && Hoist.empty()) {
      Text = Stmts[0];
    } else if (O.InCompound && Hoist.empty()) {
      const std::string Sep = atLineStart(S.SM, R.getBegin()) ? "\n" + Ind : " ";
      for (size_t I = 0; I < Stmts.size(); ++I) {
        Text += (I == 0 ? "" : Sep) + Stmts[I];
      }
    } else {
      Text = Open;
      if (!Hoist.empty()) {
        Text.append(Ind).append("  ").append(Hoist).append("\n");
      }
      for (const std::string &St : Stmts) {
        Text.append(Ind).append("  ").append(St).append("\n");
      }
      Text += Ind + "}";
      // `} else` on one line.
      Token Next;
      if (Open == " {\n" &&
          !Lexer::getRawToken(Tok.getEndLoc(), Next, S.SM, S.LO, /*IgnoreWhiteSpace=*/true) &&
          Next.is(tok::raw_identifier) && Next.getRawIdentifier() == "else") {
        Whole = CharSourceRange::getCharRange(Whole.getBegin(), Next.getLocation());
        Text += " ";
      }
    }
    if (!S.replace(Whole, Text)) {
      S.finding(O.Call->getBeginLoc(), "output kept: the edit overlaps another edit");
      return;
    }
    S.ensureRuntime();
    Wrote = true;
    Rewritten.emplace_back(S.SM.getFileOffset(Whole.getBegin()), S.SM.getFileOffset(Whole.getEnd()));
  }

  // A fresh name for a hoisted argument: no identifier of the file has it.
  std::string freshName() {
    if (Identifiers.empty()) {
      const FileID Main = S.SM.getMainFileID();
      const llvm::StringRef Buf = S.SM.getBufferData(Main);
      Lexer L(S.SM.getLocForStartOfFile(Main), S.LO, Buf.begin(), Buf.begin(), Buf.end());
      Token T;
      while (!L.LexFromRawLexer(T)) {
        if (T.is(tok::raw_identifier)) {
          Identifiers.insert(T.getRawIdentifier().str());
        }
      }
      Identifiers.insert("");
    }
    while (true) {
      std::string N = "t" + std::to_string(NextTemp++);
      if (!Identifiers.contains(N)) {
        Identifiers.insert(N);
        return N;
      }
    }
  }

  // The directives of a printf format: the literal text between them and,
  // for each directive, its conversion ('d', 'u', 's', 'c') and length
  // ("", "l", "z"). False with the reason for anything else.
  struct Directive {
    char Conv = 0;
    std::string Length;
  };
  static bool parseFormat(const std::string &F, std::vector<std::string> &Lits, std::vector<Directive> &Dirs,
                          std::string &Why) {
    Lits.assign(1, "");
    for (size_t I = 0; I < F.size(); ++I) {
      if (F[I] != '%') {
        Lits.back() += F[I];
        continue;
      }
      size_t J = I + 1;
      if (J < F.size() && F[J] == '%') {
        Lits.back() += '%';
        I = J;
        continue;
      }
      Directive D;
      if (J < F.size() && (F[J] == 'l' || F[J] == 'z')) {
        D.Length = F.substr(J, 1);
        ++J;
      }
      if (J >= F.size()) {
        Why = "the format ends inside a directive";
        return false;
      }
      D.Conv = F[J];
      const bool Int = D.Conv == 'd' || D.Conv == 'i' || D.Conv == 'u';
      const bool Ok = (Int && (D.Length.empty() || D.Length == "l")) || (D.Length == "z" && D.Conv == 'u') ||
                      (D.Length.empty() && (D.Conv == 's' || D.Conv == 'c'));
      if (!Ok) {
        size_t K = I + 1;
        while (K < F.size() && std::string_view("diouxXeEfFgGaAcspn%").find(F[K]) == std::string_view::npos) {
          ++K;
        }
        Why = "directive '" + F.substr(I, K - I + 1) + "' not handled";
        return false;
      }
      Dirs.push_back(D);
      Lits.emplace_back();
      I = J;
    }
    return true;
  }

  // The type a printf integer directive reads.
  [[nodiscard]] QualType directiveType(const Directive &D) const {
    if (D.Length == "z") {
      return S.Ctx.getSizeType();
    }
    const bool Unsigned = D.Conv == 'u';
    if (D.Length == "l") {
      return Unsigned ? S.Ctx.UnsignedLongTy : S.Ctx.LongTy;
    }
    return Unsigned ? S.Ctx.UnsignedIntTy : S.Ctx.IntTy;
  }

  static std::string directiveSpelling(const Directive &D) {
    if (D.Length == "z") {
      return "std::size_t";
    }
    const bool Unsigned = D.Conv == 'u';
    if (D.Length == "l") {
      return Unsigned ? "std::uint64_t" : "std::int64_t";
    }
    return Unsigned ? "std::uint32_t" : "std::int32_t";
  }

  // Whether the uses of V in the function are reads, assignments,
  // increments and calls of std members that return no pointer, reference
  // or iterator: nothing else can then reach V.
  bool localDoesNotEscape(const VarDecl *V, const Stmt *Body) const {
    for (const DeclRefExpr *Ref : cxxr::refsTo(Body, V)) {
      if (Ref->refersToEnclosingVariableOrCapture()) {
        return false;
      }
      const Stmt *Child = Ref;
      const Stmt *P = S.parentStmt(Ref);
      while (P != nullptr && (isa<ParenExpr>(P) || (isa<ImplicitCastExpr>(P) &&
                                                    cast<ImplicitCastExpr>(P)->getCastKind() == CK_NoOp))) {
        Child = P;
        P = S.parentStmt(P);
      }
      if (P == nullptr) {
        return false;
      }
      if (const auto *ICE = dyn_cast<ImplicitCastExpr>(P);
          ICE != nullptr && ICE->getCastKind() == CK_LValueToRValue) {
        continue;
      }
      if (isa<UnaryExprOrTypeTraitExpr>(P)) {
        continue;
      }
      if (const auto *BO = dyn_cast<BinaryOperator>(P);
          BO != nullptr && BO->isAssignmentOp() && BO->getLHS() == Child) {
        continue;
      }
      if (const auto *UO = dyn_cast<UnaryOperator>(P); UO != nullptr && UO->isIncrementDecrementOp()) {
        continue;
      }
      if (const auto *ME = dyn_cast<MemberExpr>(P); ME != nullptr && !ME->isArrow()) {
        const auto *MC = dyn_cast_or_null<CXXMemberCallExpr>(S.parentStmt(ME));
        const CXXMethodDecl *MD = MC != nullptr ? MC->getMethodDecl() : nullptr;
        if (MD != nullptr && inStd(MD->getParent())) {
          const QualType R = MD->getReturnType();
          if (R->isVoidType() || R->isArithmeticType()) {
            continue;
          }
        }
      }
      return false;
    }
    return true;
  }

  // Whether E reads only what the effectful argument Eff cannot change:
  // literals, enumerators, const objects, and automatic locals of the
  // function that Eff does not name and that do not escape.
  bool stableOperand(const Stmt *E, const Expr *Eff, const Stmt *Body) const {
    if (E == nullptr) {
      return true;
    }
    if (const auto *DRE = dyn_cast<DeclRefExpr>(E)) {
      const ValueDecl *D = DRE->getDecl();
      if (isa<EnumConstantDecl>(D)) {
        return true;
      }
      const auto *V = dyn_cast<VarDecl>(D);
      if (V == nullptr || V->getType()->isReferenceType()) {
        return false;
      }
      if (V->getType().isConstQualified() && !V->getType().isVolatileQualified() &&
          !V->getType()->isRecordType()) {
        return true;
      }
      return V->hasLocalStorage() && !DRE->refersToEnclosingVariableOrCapture() &&
             std::ranges::all_of(cxxr::refsTo(Eff, V),
                                 [&](const DeclRefExpr *R) { return cxxr::isPureRead(R, S); }) &&
             localDoesNotEscape(V, Body);
    }
    if (const CXXMethodDecl *MD = isa<Expr>(E) ? calledMethod(cast<Expr>(E)) : nullptr;
        MD != nullptr && isStdObserver(MD)) {
      if (const auto *MC = dyn_cast<CXXMemberCallExpr>(E)) {
        const auto *Obj = dyn_cast<DeclRefExpr>(MC->getImplicitObjectArgument()->IgnoreParenImpCasts());
        if (Obj == nullptr || !stableOperand(Obj, Eff, Body)) {
          return false;
        }
        return std::ranges::all_of(MC->arguments(),
                                   [&](const Expr *A) { return stableOperand(A, Eff, Body); });
      }
      return false;
    }
    if (isa<MemberExpr, ArraySubscriptExpr, CXXThisExpr, CallExpr, CXXConstructExpr, LambdaExpr>(E)) {
      return false;
    }
    if (const auto *UO = dyn_cast<UnaryOperator>(E); UO != nullptr && (UO->getOpcode() == UO_Deref)) {
      return false;
    }
    return std::ranges::all_of(E->children(), [&](const Stmt *C) { return stableOperand(C, Eff, Body); });
  }

  bool printfPieces(const CallExpr *E, std::vector<Piece> &Out, std::string &Hoist, std::string &Why) {
    if (E->getNumArgs() == 0) {
      Why = "no format";
      return false;
    }
    const std::optional<std::string> Fmt = literalBytes(E->getArg(0));
    if (!Fmt) {
      Why = "the format is not a string literal";
      return false;
    }
    std::vector<std::string> Lits;
    std::vector<Directive> Dirs;
    if (!parseFormat(*Fmt, Lits, Dirs, Why)) {
      return false;
    }
    if (Dirs.size() + 1 != E->getNumArgs()) {
      Why = std::to_string(E->getNumArgs() - 1) + " arguments for " + std::to_string(Dirs.size()) +
            " directives";
      return false;
    }
    // Arguments with effects.
    std::optional<unsigned> Eff;
    for (unsigned I = 0; I < Dirs.size(); ++I) {
      if (effectful(E->getArg(I + 1), S.Ctx)) {
        if (Eff) {
          Why = "two or more arguments have side effects (printf evaluates them all before printing)";
          return false;
        }
        Eff = I;
      }
    }
    if (Eff) {
      const FunctionDecl *FD = S.enclosingFunction(E);
      const Stmt *Body = FD != nullptr ? FD->getBody() : nullptr;
      const Expr *EffArg = E->getArg(*Eff + 1);
      for (unsigned I = 0; I < Dirs.size(); ++I) {
        if (I != *Eff && (Body == nullptr || !stableOperand(E->getArg(I + 1), EffArg, Body))) {
          Why = "an argument may read what the argument with side effects changes";
          return false;
        }
      }
      if (Dirs[*Eff].Conv == 's') {
        Why = "the %s argument has side effects";
        return false;
      }
    }
    for (unsigned I = 0; I < Dirs.size(); ++I) {
      Out.push_back(Piece{.Lit = true, .Text = Lits[I]});
      const Directive &D = Dirs[I];
      const Expr *A = E->getArg(I + 1);
      const Expr *W = A->IgnoreImpCasts();
      if (D.Conv == 'c') {
        const std::optional<std::string> B = charByte(A);
        if (!B) {
          Why = "%c of something other than a literal of a printable character";
          return false;
        }
        Out.push_back(Piece{.Lit = true, .Text = *B});
        continue;
      }
      if (D.Conv == 's') {
        if (const std::optional<std::string> B = literalBytes(A)) {
          Out.push_back(Piece{.Lit = true, .Text = *B});
          continue;
        }
        if (!isCharPointerOrArray(W->getType())) {
          Why = "argument " + std::to_string(I + 1) + " of %s is not a pointer to char";
          return false;
        }
        const std::string T = textOf(A);
        if (T.empty()) {
          Why = "an argument is written inside a macro expansion";
          return false;
        }
        Out.push_back(Piece{.Lit = false, .Text = T});
        continue;
      }
      // An integer directive: the promoted argument must have its width.
      const QualType F = directiveType(D);
      const QualType P = A->getType().getCanonicalType().getUnqualifiedType();
      const QualType FC = F.getCanonicalType();
      const QualType Other = FC->isSignedIntegerType() ? S.Ctx.getCorrespondingUnsignedType(FC)
                                                       : S.Ctx.getCorrespondingSignedType(FC);
      if (P != FC && P != Other.getCanonicalType()) {
        Why = "argument " + std::to_string(I + 1) + " does not have the type its directive reads";
        return false;
      }
      if (!W->getType()->isIntegralOrEnumerationType()) {
        Why = "argument " + std::to_string(I + 1) + " is not an integer";
        return false;
      }
      const std::string Spell = directiveSpelling(D);
      const bool Exact = W->getType().getCanonicalType().getUnqualifiedType() == FC;
      std::string T;
      if (const std::optional<llvm::APSInt> V = cxxr::literalValue(A, S.Ctx); V && !Exact) {
        llvm::APSInt Conv = V->extOrTrunc(S.Ctx.getIntWidth(F));
        Conv.setIsUnsigned(F->isUnsignedIntegerType());
        if (const std::optional<std::string> L = cxxr::spellLiteral(Conv, F, S.Ctx)) {
          T = *L;
        }
      }
      if (T.empty()) {
        const std::string Src = textOf(A);
        if (Src.empty()) {
          Why = "an argument is written inside a macro expansion";
          return false;
        }
        T = Exact ? Src : castTo(Spell, Src);
      }
      if (Eff == I) {
        const bool First =
            std::ranges::all_of(Out, [](const Piece &Pc) { return Pc.Lit && Pc.Text.empty(); });
        if (!First) {
          const std::string N = freshName();
          Hoist = "const ";
          Hoist.append(Spell).append(" ").append(N).append(" = ").append(T).append(";");
          T = N;
        }
      }
      Out.push_back(Piece{.Lit = false, .Text = T});
    }
    Out.push_back(Piece{.Lit = true, .Text = Lits.back()});
    return true;
  }

  bool putsPieces(const CallExpr *E, std::vector<Piece> &Out, std::string &Why) const {
    if (E->getNumArgs() != 1) {
      Why = "not one argument";
      return false;
    }
    const Expr *A = E->getArg(0);
    if (const std::optional<std::string> B = literalBytes(A)) {
      Out.push_back(Piece{.Lit = true, .Text = *B + "\n"});
      return true;
    }
    if (!isCharPointerOrArray(A->IgnoreImpCasts()->getType())) {
      Why = "the argument is not a pointer to char";
      return false;
    }
    const std::string T = textOf(A);
    if (T.empty()) {
      Why = "the argument is written inside a macro expansion";
      return false;
    }
    Out.push_back(Piece{.Lit = false, .Text = T});
    Out.push_back(Piece{.Lit = true, .Text = "\n"});
    return true;
  }

  bool putcharPieces(const CallExpr *E, std::vector<Piece> &Out, std::string &Why) const {
    if (E->getNumArgs() != 1) {
      Why = "not one argument";
      return false;
    }
    const std::optional<std::string> B = charByte(E->getArg(0));
    if (!B) {
      Why = "the argument is not a literal of a printable character";
      return false;
    }
    Out.push_back(Piece{.Lit = true, .Text = *B});
    return true;
  }

  bool coutPieces(const Expr *Root, std::vector<Piece> &Out, std::string &Why) const {
    std::vector<const CXXOperatorCallExpr *> Ops;
    const auto *Op = dyn_cast<CXXOperatorCallExpr>(Root);
    while (Op != nullptr) {
      Ops.push_back(Op);
      Op = dyn_cast<CXXOperatorCallExpr>(Op->getArg(0)->IgnoreParenImpCasts());
    }
    std::ranges::reverse(Ops);
    for (const CXXOperatorCallExpr *Op : Ops) {
      if (!coutOperand(Op, Out, Why)) {
        return false;
      }
    }
    return true;
  }

  bool coutOperand(const CXXOperatorCallExpr *Op, std::vector<Piece> &Out, std::string &Why) const {
    const FunctionDecl *FD = Op->getDirectCallee();
    const unsigned PI = isa_and_nonnull<CXXMethodDecl>(FD) ? 0 : 1;
    if (FD == nullptr || FD->getNumParams() <= PI) {
      Why = "an operator<< that is not the library's";
      return false;
    }
    const Expr *A = Op->getArg(1);
    const Expr *W = A->IgnoreParenImpCasts();
    if (const auto *DRE = dyn_cast<DeclRefExpr>(W)) {
      if (const auto *F = dyn_cast<FunctionDecl>(DRE->getDecl())) {
        if (inStd(F) && declName(F) == "endl") {
          Out.push_back(Piece{.Lit = true, .Text = "\n"});
          return true;
        }
        Why = "a manipulator other than std::endl";
        return false;
      }
    }
    if (!inSystem(S.SM, FD->getLocation())) {
      Why = "an operator<< that is not the library's";
      return false;
    }
    const QualType PT =
        FD->getParamDecl(PI)->getType().getNonReferenceType().getCanonicalType().getUnqualifiedType();
    const QualType WT = W->getType().getCanonicalType().getUnqualifiedType();
    if (const auto *B = dyn_cast<BuiltinType>(PT)) {
      if (B->getKind() == BuiltinType::Bool) {
        if (!WT->isBooleanType()) {
          Why = "a value converted to bool";
          return false;
        }
        const std::string T = textOf(A);
        if (T.empty()) {
          Why = "an operand is written inside a macro expansion";
          return false;
        }
        Out.push_back(Piece{.Lit = false, .Text = castTo("std::int32_t", T)});
        return true;
      }
      if (B->isCharType()) {
        const std::optional<std::string> C = isa<CharacterLiteral>(W) ? charByte(W) : std::nullopt;
        if (!C) {
          Why = "prints a character that is not a literal";
          return false;
        }
        Out.push_back(Piece{.Lit = true, .Text = *C});
        return true;
      }
      if (B->isInteger()) {
        if (!WT->isIntegralOrEnumerationType()) {
          Why = "a value converted to an integer";
          return false;
        }
        const std::string Src = textOf(A);
        if (Src.empty()) {
          Why = "an operand is written inside a macro expansion";
          return false;
        }
        if (WT == PT) {
          Out.push_back(Piece{.Lit = false, .Text = Src});
          return true;
        }
        const std::optional<std::string> Spell = cxxr::spellType(PT, S.Ctx);
        if (!Spell) {
          Why = "prints a value as '" + PT.getAsString() + "'";
          return false;
        }
        Out.push_back(Piece{.Lit = false, .Text = castTo(*Spell, Src)});
        return true;
      }
      Why = "prints a value of type '" + PT.getAsString() + "'";
      return false;
    }
    if (const auto *Ptr = PT->getAs<PointerType>()) {
      if (!Ptr->getPointeeType()->isSpecificBuiltinType(BuiltinType::Char_S)) {
        Why = "prints a value of type '" + PT.getAsString() + "'";
        return false;
      }
      if (const std::optional<std::string> L = literalBytes(A)) {
        Out.push_back(Piece{.Lit = true, .Text = *L});
        return true;
      }
      if (!isCharPointerOrArray(WT)) {
        Why = "prints a value converted to a string";
        return false;
      }
      const std::string T = textOf(A);
      if (T.empty()) {
        Why = "an operand is written inside a macro expansion";
        return false;
      }
      Out.push_back(Piece{.Lit = false, .Text = T});
      return true;
    }
    if (isCharString(PT) && isCharString(WT)) {
      const std::string T = textOf(A);
      if (T.empty()) {
        Why = "an operand is written inside a macro expansion";
        return false;
      }
      Out.push_back(Piece{.Lit = false, .Text = T});
      return true;
    }
    Why = "prints a value of type '" + W->getType().getAsString() + "'";
    return false;
  }

  // ---- Headers ----

  // Whether the file still refers to a declaration of the iostream headers
  // outside the statements this run rewrote.
  class IostreamUses : public RecursiveASTVisitor<IostreamUses> {
  public:
    explicit IostreamUses(const Include &P) : P(P) {}
    bool Found = false;
    bool VisitDeclRefExpr(DeclRefExpr *E) {
      check(E->getDecl(), E->getBeginLoc());
      return true;
    }
    bool VisitMemberExpr(MemberExpr *E) {
      check(E->getMemberDecl(), E->getBeginLoc());
      return true;
    }
    bool VisitCXXConstructExpr(CXXConstructExpr *E) {
      check(E->getConstructor(), E->getBeginLoc());
      return true;
    }
    bool VisitTypeLoc(TypeLoc TL) {
      const QualType T = TL.getType();
      if (const auto *TT = T->getAs<TypedefType>()) {
        check(TT->getDecl(), TL.getBeginLoc());
      }
      if (const TagDecl *TD = T->getAsTagDecl()) {
        check(TD, TL.getBeginLoc());
      }
      return true;
    }

  private:
    const Include &P;
    void check(const Decl *D, SourceLocation Loc) {
      if (Found || D == nullptr || Loc.isInvalid()) {
        return;
      }
      const SourceManager &SM = P.S.SM;
      const SourceLocation EL = SM.getExpansionLoc(Loc);
      if (!SM.isInMainFile(EL)) {
        return;
      }
      const unsigned Off = SM.getFileOffset(EL);
      for (const auto &[B, E] : P.Rewritten) {
        if (Off >= B && Off < E) {
          return;
        }
      }
      const SourceLocation DL = SM.getSpellingLoc(D->getLocation());
      if (DL.isInvalid()) {
        return;
      }
      const llvm::StringRef File = llvm::sys::path::filename(SM.getFilename(DL));
      static const std::set<std::string> Iostream = {
          "iostream",   "ostream",         "istream",       "ios",           "iosfwd",          "streambuf",
          "ios_base.h", "basic_ios.h",     "basic_ios.tcc", "ostream.tcc",   "istream.tcc",     "ostream.h",
          "istream.h",  "locale_facets.h", "iomanip",       "streambuf.tcc", "ostream_insert.h"};
      if (Iostream.contains(File.str())) {
        Found = true;
      }
    }
  };

  void headers() {
    const bool Runtime = Wrote || S.mainIncludesRuntime();
    if (!Runtime) {
      return;
    }
    IostreamUses U(*this);
    U.TraverseDecl(S.Ctx.getTranslationUnitDecl());
    static const std::set<std::string> Provided = {
        "array",       "charconv", "concepts", "cstddef",  "cstdint", "cstdio",   "cstdlib",
        "expected",    "limits",   "memory",   "optional", "span",    "string",   "string_view",
        "type_traits", "utility",  "variant",  "vector",   "stdio.h", "stdint.h", "stddef.h"};
    const FileID Main = S.SM.getMainFileID();
    const llvm::StringRef Buf = S.SM.getBufferData(Main);
    const SourceLocation Start = S.SM.getLocForStartOfFile(Main);
    Lexer L(Start, S.LO, Buf.begin(), Buf.begin(), Buf.end());
    Token T;
    int Depth = 0;
    while (!L.LexFromRawLexer(T)) {
      if (!T.is(tok::hash) || !T.isAtStartOfLine()) {
        continue;
      }
      const unsigned HashOff = S.SM.getFileOffset(T.getLocation());
      Token D;
      if (L.LexFromRawLexer(D) || !D.is(tok::raw_identifier)) {
        continue;
      }
      const llvm::StringRef Dir = D.getRawIdentifier();
      if (Dir == "if" || Dir == "ifdef" || Dir == "ifndef") {
        ++Depth;
        continue;
      }
      if (Dir == "endif") {
        --Depth;
        continue;
      }
      if (Dir != "include") {
        continue;
      }
      // The rest of the line: the header name.
      const unsigned After = S.SM.getFileOffset(D.getEndLoc());
      size_t Eol = Buf.find('\n', After);
      if (Eol == llvm::StringRef::npos) {
        Eol = Buf.size();
      }
      const llvm::StringRef Rest = Buf.substr(After, Eol - After).trim();
      const bool Angled = Rest.starts_with("<");
      const size_t Close = Rest.find(Angled ? '>' : '"', 1);
      if (Rest.size() < 2 || (!Angled && !Rest.starts_with("\"")) || Close == llvm::StringRef::npos) {
        continue;
      }
      const std::string Name = Rest.substr(1, Close - 1).str();
      const std::string Shown = Angled ? "<" + Name + ">" : "\"" + Name + "\"";
      if (!Angled && Name == "charybdis.hpp") {
        continue;
      }
      const SourceLocation HashLoc = Start.getLocWithOffset(static_cast<int>(HashOff));
      if (Depth > 0) {
        S.finding(HashLoc, "header " + Shown + " kept: included under a condition");
        continue;
      }
      const bool Remove = Angled && (Provided.contains(Name) || (Name == "iostream" && !U.Found));
      if (!Remove) {
        S.finding(HashLoc, "header " + Shown + " kept: not provided by charybdis.hpp");
        continue;
      }
      // The whole line, with its newline, when the directive is alone on
      // it; otherwise just the directive.
      unsigned LineStart = HashOff;
      while (LineStart > 0 && (Buf[LineStart - 1] == ' ' || Buf[LineStart - 1] == '\t')) {
        --LineStart;
      }
      const unsigned End = Eol < Buf.size() ? static_cast<unsigned>(Eol) + 1 : static_cast<unsigned>(Eol);
      const bool Alone = LineStart == 0 || Buf[LineStart - 1] == '\n';
      const unsigned B = Alone ? LineStart : HashOff;
      const CharSourceRange R = CharSourceRange::getCharRange(Start.getLocWithOffset(static_cast<int>(B)),
                                                              Start.getLocWithOffset(static_cast<int>(End)));
      if (!S.replace(R, "")) {
        S.finding(HashLoc, "header " + Shown + " kept: the edit overlaps another edit");
      }
    }
  }
};

void run(cxxr::Session &S) {
  Include P(S);
  P.run();
}

const cxxr::RegisterPass Reg("include", "output through cb::print, and charybdis.hpp as the one header", run);

} // namespace
