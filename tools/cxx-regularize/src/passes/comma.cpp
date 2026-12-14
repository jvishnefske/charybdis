// Pass comma: the comma operator becomes a sequence of statements
// (docs/cxx-passes.md).
//
// The built-in comma operator evaluates its left operand completely (value
// computation and side effects) before its right operand, and discards the
// left value ([expr.comma]). So:
//
// - an expression statement `a, b, c;` is `a; b; c;`: the same
//   evaluations in the same order; a discarded comma expression and its
//   discarded right operand undergo the same conversions;
// - `return a, b;` is `a; return b;`: `a` is evaluated before `b` either
//   way and the value returned is `b`'s. Refused when the function returns
//   a class (a returned id-expression would be moved, the comma's operand
//   is copied) or `decltype(auto)` (the comma's type is a reference where
//   an id-expression's is not);
// - `T x = (a, b);` for an automatic local alone in its declaration is
//   `a; T x = b;`, unless `a` names x or the type is `decltype(auto)`.
//
// The temporaries of a left operand would now be destroyed at the end of
// its own statement instead of the end of the whole expression: refused
// when a left operand creates a temporary with a destructor. An overloaded
// comma is an ordinary call with unspecified operand order before C++17
// and different semantics: refused. A statement-position sequence that is
// not directly in a block is wrapped in braces; an operand that would read
// as a declaration (`T(x);`) is parenthesised. Commas in a for-loop header
// are left to the for pass, and commas anywhere else in an expression are
// left: both reported.
//
// The pass also reports, and never reorders, calls with two or more
// arguments that have side effects: their order of evaluation is
// unspecified, and any fixed order the subset would write could differ
// from the compiler's.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"

#include "clang/AST/ExprCXX.h"
#include "clang/AST/ParentMapContext.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/Lex/Lexer.h"

#include <algorithm>
#include <string>
#include <vector>

using namespace clang;

namespace {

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

// A const, non-throwing member function of a std class (size(), empty()):
// a read without effect.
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

// cxxr::hasEffects, except that std observers are reads.
bool effectful(const Expr *E, const ASTContext &Ctx) {
  if (!cxxr::hasEffects(E, Ctx)) {
    return false;
  }
  auto AnyChild = [&](bool &HasExprChild) {
    bool Any = false;
    for (const Stmt *C : E->children()) {
      if (const auto *CE = dyn_cast_or_null<Expr>(C)) {
        HasExprChild = true;
        Any = Any || effectful(CE, Ctx);
      }
    }
    return Any;
  };
  bool HasExprChild = false;
  if (isStdObserver(calledMethod(E))) {
    return AnyChild(HasExprChild);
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
  return AnyChild(HasExprChild) || !HasExprChild;
}

bool hasDestructibleTemporary(const Stmt *S) {
  if (S == nullptr || isa<LambdaExpr>(S)) {
    return false;
  }
  if (isa<CXXBindTemporaryExpr>(S)) {
    return true;
  }
  return std::ranges::any_of(S->children(), [](const Stmt *C) { return hasDestructibleTemporary(C); });
}

const BinaryOperator *asComma(const Expr *E) {
  const auto *BO = dyn_cast<BinaryOperator>(E->IgnoreParens());
  return BO != nullptr && BO->getOpcode() == BO_Comma ? BO : nullptr;
}

// The operands of a comma expression, nested commas flattened, in order.
void flatten(const Expr *E, std::vector<const Expr *> &Out) {
  if (const BinaryOperator *BO = asComma(E)) {
    flatten(BO->getLHS(), Out);
    flatten(BO->getRHS(), Out);
    return;
  }
  Out.push_back(E);
}

// Whether the operand, written first in a statement, could be read as a
// declaration: its leftmost subexpression is a functional cast `T(x)`.
bool startsWithFunctionalCast(const Stmt *E) {
  while (E != nullptr) {
    if (isa<CXXFunctionalCastExpr, CXXTemporaryObjectExpr, CXXUnresolvedConstructExpr>(E)) {
      return true;
    }
    const Stmt *Next = nullptr;
    for (const Stmt *C : E->children()) {
      if (C != nullptr && C->getBeginLoc() == E->getBeginLoc()) {
        Next = C;
        break;
      }
    }
    E = Next;
  }
  return false;
}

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

class CommaVisitor : public RecursiveASTVisitor<CommaVisitor> {
public:
  explicit CommaVisitor(cxxr::Session &S) : S(S) {}

  bool VisitBinaryOperator(BinaryOperator *E) {
    if (E->getOpcode() != BO_Comma || !S.SM.isInMainFile(S.SM.getExpansionLoc(E->getOperatorLoc()))) {
      return true;
    }
    // Only the outermost comma of a nest: the inner ones are its operands.
    const Stmt *Full = E;
    const Stmt *P = S.parentStmt(E);
    while (P != nullptr && isa<ParenExpr>(P)) {
      Full = P;
      P = S.parentStmt(P);
    }
    if (const auto *PB = dyn_cast_or_null<BinaryOperator>(P); PB != nullptr && PB->getOpcode() == BO_Comma) {
      return true;
    }
    handle(E, cast<Expr>(Full));
    return true;
  }

  bool VisitCXXOperatorCallExpr(CXXOperatorCallExpr *E) {
    if (E->getOperator() == OO_Comma && S.SM.isInMainFile(S.SM.getExpansionLoc(E->getOperatorLoc()))) {
      S.finding(E->getOperatorLoc(), "overloaded comma operator kept: it is a call, not a sequence");
    }
    if (isSequenced(E->getOperator())) {
      return true;
    }
    const unsigned First = isa_and_nonnull<CXXMethodDecl>(E->getDirectCallee()) ? 1 : 0;
    reportOrder(E, First);
    return true;
  }

  bool VisitCallExpr(CallExpr *E) {
    if (isa<CXXOperatorCallExpr>(E)) {
      return true;
    }
    reportOrder(E, 0);
    return true;
  }

  bool VisitCXXConstructExpr(CXXConstructExpr *E) {
    if (E->isListInitialization() || E->getNumArgs() < 2) {
      return true;
    }
    unsigned N = 0;
    for (const Expr *A : E->arguments()) {
      if (!isa<CXXDefaultArgExpr>(A) && effectful(A, S.Ctx)) {
        ++N;
      }
    }
    if (N >= 2 && S.inMainFile(S.SM.getExpansionLoc(E->getBeginLoc()))) {
      S.finding(E->getBeginLoc(),
                std::to_string(N) + " constructor arguments have side effects: their order of evaluation is "
                                    "unspecified (left as written)");
    }
    return true;
  }

private:
  cxxr::Session &S;

  // Overloaded operators whose operands C++17 sequences as the built-in's.
  static bool isSequenced(OverloadedOperatorKind K) {
    switch (K) {
    case OO_LessLess:
    case OO_GreaterGreater:
    case OO_Equal:
    case OO_PlusEqual:
    case OO_MinusEqual:
    case OO_StarEqual:
    case OO_SlashEqual:
    case OO_PercentEqual:
    case OO_CaretEqual:
    case OO_AmpEqual:
    case OO_PipeEqual:
    case OO_LessLessEqual:
    case OO_GreaterGreaterEqual:
    case OO_Subscript:
    case OO_ArrowStar:
    case OO_Comma:
    case OO_AmpAmp:
    case OO_PipePipe:
      return true;
    default:
      return false;
    }
  }

  void reportOrder(const CallExpr *E, unsigned First) {
    if (E->getNumArgs() < First + 2 || !S.inMainFile(S.SM.getExpansionLoc(E->getBeginLoc()))) {
      return;
    }
    unsigned N = 0;
    for (unsigned I = First; I < E->getNumArgs(); ++I) {
      const Expr *A = E->getArg(I);
      if (!isa<CXXDefaultArgExpr>(A) && effectful(A, S.Ctx)) {
        ++N;
      }
    }
    if (N >= 2) {
      S.finding(E->getBeginLoc(),
                std::to_string(N) + " arguments have side effects: their order of evaluation is unspecified "
                                    "(left as written)");
    }
  }

  // The statement position of a node: whether it is one, and whether a
  // sequence of statements may replace it without braces.
  bool statementOf(const Stmt *Node, bool &InCompound) const {
    const Stmt *P = S.parentStmt(Node);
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
      const Stmt *Up = P;
      while (Up != nullptr && isa<SwitchCase, LabelStmt>(Up)) {
        Up = S.parentStmt(Up);
      }
      InCompound = Up != nullptr && isa<CompoundStmt>(Up);
      return true;
    }
    return false;
  }

  // The text of an operand as a statement's expression.
  std::string operandText(const Expr *E) const {
    const Expr *U = E;
    while (const auto *P = dyn_cast<ParenExpr>(U)) {
      if (asComma(P->getSubExpr()) != nullptr) {
        break;
      }
      U = P->getSubExpr();
    }
    const CharSourceRange R = S.fileRange(U->getSourceRange());
    if (R.isInvalid()) {
      return {};
    }
    return S.text(R);
  }

  // Replaces [Begin, End) with the statements, in sequence when in a
  // block, else in braces (opened on the parent's line when the statement
  // is on its own line).
  void emit(SourceLocation Begin, SourceLocation End, bool InCompound, const std::vector<std::string> &Stmts,
            SourceLocation Report) {
    const llvm::StringRef Buf = S.SM.getBufferData(S.SM.getMainFileID());
    const SourceLocation FileStart = S.SM.getLocForStartOfFile(S.SM.getMainFileID());
    CharSourceRange Whole = CharSourceRange::getCharRange(Begin, End);
    std::string Ind = lineIndent(S.SM, Begin);
    std::string Text;
    if (InCompound) {
      const std::string Sep = atLineStart(S.SM, Begin) ? "\n" + Ind : " ";
      for (size_t I = 0; I < Stmts.size(); ++I) {
        Text += (I == 0 ? "" : Sep) + Stmts[I];
      }
    } else {
      std::string Open = "{\n";
      unsigned B = S.SM.getFileOffset(Begin);
      bool Newline = false;
      while (B > 0 && (Buf[B - 1] == ' ' || Buf[B - 1] == '\t' || Buf[B - 1] == '\n')) {
        Newline = Newline || Buf[B - 1] == '\n';
        --B;
      }
      const size_t LineStart = Buf.rfind('\n', B == 0 ? 0 : B - 1);
      const llvm::StringRef Prev = Buf.slice(LineStart == llvm::StringRef::npos ? 0 : LineStart + 1, B);
      if (Newline && B > 0 && !Prev.contains("//") && !Prev.contains("*/")) {
        const SourceLocation BL = FileStart.getLocWithOffset(static_cast<int>(B));
        Whole = CharSourceRange::getCharRange(BL, End);
        Ind = lineIndent(S.SM, BL);
        Open = " {\n";
      }
      Text = Open;
      for (const std::string &St : Stmts) {
        Text.append(Ind).append("  ").append(St).append("\n");
      }
      Text += Ind + "}";
      Token Next;
      if (Open == " {\n" && !Lexer::getRawToken(End, Next, S.SM, S.LO, /*IgnoreWhiteSpace=*/true) &&
          Next.is(tok::raw_identifier) && Next.getRawIdentifier() == "else") {
        Whole = CharSourceRange::getCharRange(Whole.getBegin(), Next.getLocation());
        Text += " ";
      }
    }
    if (!S.replace(Whole, Text)) {
      S.finding(Report, "comma operator kept: the edit overlaps another edit");
    }
  }

  // The end of the `;` after a file location, or invalid.
  [[nodiscard]] SourceLocation afterSemi(SourceLocation EndOfLastToken) const {
    Token Tok;
    if (Lexer::getRawToken(EndOfLastToken, Tok, S.SM, S.LO, /*IgnoreWhiteSpace=*/true) ||
        !Tok.is(tok::semi)) {
      return {};
    }
    return Tok.getEndLoc();
  }

  // The statements `op;` for the operands but the last, or false with a
  // finding.
  bool leading(const std::vector<const Expr *> &Ops, size_t Count, std::vector<std::string> &Out,
               SourceLocation Loc) {
    for (size_t I = 0; I < Count; ++I) {
      if (hasDestructibleTemporary(Ops[I])) {
        S.finding(Loc, "comma operator kept: a temporary of a left operand would be destroyed earlier");
        return false;
      }
      std::string T = operandText(Ops[I]);
      if (T.empty()) {
        S.finding(Loc, "comma operator kept: an operand is written inside a macro expansion");
        return false;
      }
      if (startsWithFunctionalCast(Ops[I])) {
        T.insert(0, "(").append(")");
      }
      Out.push_back(T + ";");
    }
    return true;
  }

  void handle(const BinaryOperator *E, const Expr *Full) {
    const SourceLocation Loc = E->getOperatorLoc();
    if (Loc.isMacroID()) {
      S.finding(Loc, "comma operator kept: written inside a macro expansion");
      return;
    }
    if (E->isTypeDependent() || E->getLHS()->isTypeDependent() || E->getRHS()->isTypeDependent()) {
      S.finding(Loc, "comma operator kept: an operand has a dependent type (it may be overloaded)");
      return;
    }
    // The node in its context: through an ExprWithCleanups.
    const Stmt *Node = Full;
    const Stmt *P = S.parentStmt(Full);
    // (A one-argument construction is the conversion of the value to the
    // declared or returned class, which the last operand gets the same way.)
    while (P != nullptr &&
           (isa<ExprWithCleanups, ImplicitCastExpr, MaterializeTemporaryExpr, CXXBindTemporaryExpr>(P) ||
            (isa<CXXConstructExpr>(P) && cast<CXXConstructExpr>(P)->getNumArgs() == 1))) {
      Node = P;
      P = S.parentStmt(P);
    }
    std::vector<const Expr *> Ops;
    flatten(Full, Ops);
    if (const auto *F = dyn_cast_or_null<ForStmt>(P); F != nullptr && F->getBody() != Node) {
      S.finding(Loc, "comma operator in a for-loop header left to the for pass");
      return;
    }
    bool InCompound = false;
    if (P != nullptr && statementOf(Node, InCompound)) {
      expressionStatement(Ops, Node, InCompound, Loc);
      return;
    }
    if (const auto *R = dyn_cast_or_null<ReturnStmt>(P)) {
      returnStatement(Ops, R, Loc);
      return;
    }
    if (P == nullptr) {
      // The initializer of a declaration, if anything.
      const DynTypedNodeList Parents = S.Ctx.getParents(*Node);
      const auto *VD = Parents.empty() ? nullptr : Parents[0].get<VarDecl>();
      if (VD != nullptr && VD->getInit() == Node) {
        declaration(Ops, VD, Full, Loc);
        return;
      }
    }
    S.finding(Loc, "comma operator inside an expression kept");
  }

  void expressionStatement(const std::vector<const Expr *> &Ops, const Stmt *Node, bool InCompound,
                           SourceLocation Loc) {
    const CharSourceRange R = S.fileRange(Node->getSourceRange());
    const SourceLocation End = R.isValid() ? afterSemi(R.getEnd()) : SourceLocation();
    if (End.isInvalid()) {
      S.finding(Loc, "comma operator kept: the statement is written inside a macro expansion");
      return;
    }
    std::vector<std::string> Stmts;
    if (!leading(Ops, Ops.size() - 1, Stmts, Loc)) {
      return;
    }
    // The last operand's temporaries die at the end of its own statement,
    // as before, after every other one.
    std::string Last = operandText(Ops.back());
    if (Last.empty()) {
      S.finding(Loc, "comma operator kept: an operand is written inside a macro expansion");
      return;
    }
    if (startsWithFunctionalCast(Ops.back())) {
      Last = "(" + Last + ")";
    }
    Stmts.push_back(Last + ";");
    emit(R.getBegin(), End, InCompound, Stmts, Loc);
  }

  // Whether a type is or contains decltype(auto).
  static bool isDecltypeAuto(QualType T) {
    const DeducedType *D = T->getContainedDeducedType();
    const auto *A = dyn_cast_or_null<AutoType>(D);
    return A != nullptr && A->isDecltypeAuto();
  }

  void returnStatement(const std::vector<const Expr *> &Ops, const ReturnStmt *Ret, SourceLocation Loc) {
    bool InCompound = false;
    if (!statementOf(Ret, InCompound)) {
      S.finding(Loc, "comma operator in a return kept: the return is not a statement of a block");
      return;
    }
    const FunctionDecl *FD = S.enclosingFunction(Ret);
    if (FD == nullptr) {
      S.finding(Loc, "comma operator in a return kept: no enclosing function");
      return;
    }
    const QualType RT = FD->getReturnType();
    const auto *FPT = FD->getType()->getAs<FunctionProtoType>();
    const QualType Declared = FPT != nullptr ? FPT->getReturnType() : RT;
    if (RT->isRecordType() || RT->isDependentType() || isDecltypeAuto(Declared) ||
        (FD->getPrimaryTemplate() == nullptr && isDecltypeAuto(FD->getDeclaredReturnType()))) {
      S.finding(Loc, "comma operator in a return kept: the function returns a class or decltype(auto)");
      return;
    }
    const CharSourceRange R = S.fileRange(Ret->getSourceRange());
    const SourceLocation End = R.isValid() ? afterSemi(R.getEnd()) : SourceLocation();
    if (End.isInvalid()) {
      S.finding(Loc, "comma operator kept: the statement is written inside a macro expansion");
      return;
    }
    std::vector<std::string> Stmts;
    if (!leading(Ops, Ops.size() - 1, Stmts, Loc)) {
      return;
    }
    const std::string Last = operandText(Ops.back());
    if (Last.empty()) {
      S.finding(Loc, "comma operator kept: an operand is written inside a macro expansion");
      return;
    }
    Stmts.push_back("return " + Last + ";");
    emit(R.getBegin(), End, InCompound, Stmts, Loc);
  }

  void declaration(const std::vector<const Expr *> &Ops, const VarDecl *VD, const Expr *Full,
                   SourceLocation Loc) {
    const auto *DS = dyn_cast_or_null<DeclStmt>([&]() -> const Stmt * {
      const DynTypedNodeList Parents = S.Ctx.getParents(*VD);
      return Parents.empty() ? nullptr : Parents[0].get<DeclStmt>();
    }());
    bool InCompound = false;
    if (DS == nullptr || !DS->isSingleDecl() || !VD->hasLocalStorage() || isa<ParmVarDecl>(VD) ||
        VD->getInitStyle() != VarDecl::CInit || !statementOf(DS, InCompound)) {
      S.finding(Loc, "comma operator in an initializer kept: not the only automatic local of a declaration "
                     "statement initialized with '='");
      return;
    }
    if (isDecltypeAuto(VD->getType()) ||
        (VD->getTypeSourceInfo() != nullptr && isDecltypeAuto(VD->getTypeSourceInfo()->getType()))) {
      S.finding(Loc, "comma operator in an initializer kept: the type is decltype(auto)");
      return;
    }
    for (size_t I = 0; I + 1 < Ops.size(); ++I) {
      if (!cxxr::refsTo(Ops[I], VD).empty()) {
        S.finding(Loc, "comma operator in an initializer kept: a left operand names the variable");
        return;
      }
    }
    const CharSourceRange DR = S.fileRange(DS->getSourceRange());
    const CharSourceRange IR = S.fileRange(Full->getSourceRange());
    const std::string Last = operandText(Ops.back());
    if (DR.isInvalid() || IR.isInvalid() || Last.empty()) {
      S.finding(Loc, "comma operator kept: written inside a macro expansion");
      return;
    }
    std::vector<std::string> Stmts;
    if (!leading(Ops, Ops.size() - 1, Stmts, Loc)) {
      return;
    }
    const llvm::StringRef Buf = S.SM.getBufferData(S.SM.getMainFileID());
    const unsigned DB = S.SM.getFileOffset(DR.getBegin());
    const unsigned DE = S.SM.getFileOffset(DR.getEnd());
    const unsigned IB = S.SM.getFileOffset(IR.getBegin());
    const unsigned IE = S.SM.getFileOffset(IR.getEnd());
    Stmts.push_back(Buf.slice(DB, IB).str() + Last + Buf.slice(IE, DE).str());
    emit(DR.getBegin(), DR.getEnd(), InCompound, Stmts, Loc);
  }
};

void run(cxxr::Session &S) {
  CommaVisitor V(S);
  V.TraverseDecl(S.Ctx.getTranslationUnitDecl());
}

const cxxr::RegisterPass Reg("comma", "comma operators -> sequences of statements", run);

} // namespace
