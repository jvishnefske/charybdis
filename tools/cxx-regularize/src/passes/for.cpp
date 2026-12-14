// Pass for: C-style `for` loops become `cb::range` loops or `while` loops
// (docs/bijection.md section 4.2, docs/cxx-passes.md).
//
// (a) The counting loop `for (T i = a; i < b; STEP) body`, STEP one of
// `++i`, `i++`, `i += 1`, `i = i + 1`, becomes
// `for (const T i : cb::range(A, B)) body`. Proof:
// - T is an integer type of cb::Integer (not bool, not a character type);
//   i is a fresh local, so nothing outside the loop sees it.
// - The body only reads i (every use is the operand of an lvalue-to-rvalue
//   conversion or of sizeof, no lambda captures it, the body never names
//   `decltype`): its value at the top of each iteration is a + k, exactly
//   cb::range's k-th value, and making it const changes no well-formed read.
// - `i < b` compares in a type C that holds every value of T. b is either a
//   variable of exactly type T that cannot change during the loop (a const
//   non-reference variable, or a non-static local or by-value parameter that
//   the function never writes and whose address never escapes), or an
//   integer constant whose value in C fits T. Either way the comparison is
//   `i < v` for one fixed value v of T, which cb::range(A, v) evaluates once.
//   A b of another type is refused: `for (int i = 0; i < n; ++i)` with a
//   `long n` above INT_MAX is a defined loop that breaks early, while
//   cb::range(0, static_cast<int>(n)) would be empty.
// - A is a converted to T the way the declaration converts it (copy
//   initialisation of an arithmetic type from an arithmetic or unscoped
//   enumeration value is static_cast), and a has no side effects, so
//   evaluating it as the range's first argument instead of the declaration's
//   initialiser is unobservable.
// - Iteration: the original runs a, a+1, ..., v-1 (the increment never
//   overflows: i < v <= max(T)) and nothing when a >= v; cb::range(A, v) is
//   empty when a >= v. `break` and `continue` mean the same in both loops.
//
// (b) Every other loop becomes `{ init; while (cond) { body step; } }`, which
// is the standard's own definition of `for` ([stmt.for]) except for
// `continue`: each `continue` of this loop (not of a nested loop; one inside
// a `switch` does belong to it) becomes `{ step; continue; }`, which runs the
// step and re-tests the condition as the original continue does. The body is
// wrapped in its own braces when it declares something at its top level, so
// that the step after it sees the names the original step sees. Refused, with
// a finding [RW-CXX-FOR]:
// - a condition that declares a variable;
// - a loop whose step names something a declaration in the body could
//   shadow at a `continue` (the copied step would see the wrong entity);
// - a loop with a `continue` whose body declares a variable with a
//   destructor (or a reference extending a temporary that has one): at the
//   original continue that destructor runs before the step, at the copied
//   step after it;
// - anything written inside a macro expansion.
// A comma in the step, `++i, --j`, becomes two statements: the left operand
// of the built-in comma is sequenced before the right and both values are
// discarded. The outer braces keep the scope of the init-statement.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"

#include "clang/AST/ExprCXX.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/AST/StmtCXX.h"
#include "clang/Lex/Lexer.h"

#include <algorithm>
#include <array>
#include <functional>
#include <map>
#include <set>

using namespace clang;

namespace {

// Whether a statement, as written, ends with a `;` outside its source range.
bool needsSemi(const Stmt *S) {
  if (isa<CompoundStmt, NullStmt, DeclStmt, CXXTryStmt>(S)) {
    return false;
  }
  if (const auto *If = dyn_cast<IfStmt>(S)) {
    return needsSemi(If->getElse() != nullptr ? If->getElse() : If->getThen());
  }
  if (const auto *W = dyn_cast<WhileStmt>(S)) {
    return needsSemi(W->getBody());
  }
  if (const auto *F = dyn_cast<ForStmt>(S)) {
    return needsSemi(F->getBody());
  }
  if (const auto *R = dyn_cast<CXXForRangeStmt>(S)) {
    return needsSemi(R->getBody());
  }
  if (const auto *Sw = dyn_cast<SwitchStmt>(S)) {
    return needsSemi(Sw->getBody());
  }
  if (const auto *L = dyn_cast<LabelStmt>(S)) {
    return needsSemi(L->getSubStmt());
  }
  if (const auto *C = dyn_cast<SwitchCase>(S)) {
    return needsSemi(C->getSubStmt());
  }
  if (const auto *A = dyn_cast<AttributedStmt>(S)) {
    return needsSemi(A->getSubStmt());
  }
  // Expressions, return, break, continue, goto, do.
  return true;
}

bool isLoop(const Stmt *S) { return isa<ForStmt, WhileStmt, DoStmt, CXXForRangeStmt>(S); }

// The continue statements that belong to a loop whose body is Body.
void collectContinues(const Stmt *S, std::vector<const ContinueStmt *> &Out) {
  if (S == nullptr || isLoop(S) || isa<LambdaExpr>(S)) {
    return;
  }
  if (const auto *C = dyn_cast<ContinueStmt>(S)) {
    Out.push_back(C);
    return;
  }
  for (const Stmt *Child : S->children()) {
    collectContinues(Child, Out);
  }
}

// Every variable declared anywhere in S.
void collectVars(const Stmt *S, std::vector<const VarDecl *> &Out) {
  if (S == nullptr) {
    return;
  }
  if (const auto *DS = dyn_cast<DeclStmt>(S)) {
    for (const Decl *D : DS->decls()) {
      if (const auto *VD = dyn_cast<VarDecl>(D)) {
        Out.push_back(VD);
      }
    }
  }
  const VarDecl *CondVar = nullptr;
  if (const auto *If = dyn_cast<IfStmt>(S)) {
    CondVar = If->getConditionVariable();
  } else if (const auto *W = dyn_cast<WhileStmt>(S)) {
    CondVar = W->getConditionVariable();
  } else if (const auto *Sw = dyn_cast<SwitchStmt>(S)) {
    CondVar = Sw->getConditionVariable();
  } else if (const auto *F = dyn_cast<ForStmt>(S)) {
    CondVar = F->getConditionVariable();
  }
  if (CondVar != nullptr) {
    Out.push_back(CondVar);
  }
  for (const Stmt *Child : S->children()) {
    collectVars(Child, Out);
  }
}

// Every name declared anywhere in S: variables, types, functions.
void collectNames(const Stmt *S, std::set<std::string> &Out) {
  if (S == nullptr) {
    return;
  }
  if (const auto *DS = dyn_cast<DeclStmt>(S)) {
    for (const Decl *D : DS->decls()) {
      if (const auto *ND = dyn_cast<NamedDecl>(D); ND != nullptr && ND->getIdentifier() != nullptr) {
        Out.insert(ND->getName().str());
      }
    }
  }
  std::vector<const VarDecl *> Vars;
  collectVars(S, Vars);
  for (const VarDecl *VD : Vars) {
    if (VD->getIdentifier() != nullptr) {
      Out.insert(VD->getName().str());
    }
  }
  for (const Stmt *Child : S->children()) {
    collectNames(Child, Out);
  }
}

// Whether destroying the variable at the end of its scope may run code: a
// destructor of its type or of a temporary its reference keeps alive.
bool hasDestruction(const VarDecl *VD) {
  const QualType T = VD->getType();
  if (T->isDependentType() || T->isInstantiationDependentType()) {
    return true;
  }
  if (T.isDestructedType() != QualType::DK_none) {
    return true;
  }
  if (!T->isReferenceType() || VD->getInit() == nullptr) {
    return false;
  }
  // A reference bound to a temporary extends its life to the reference's.
  bool Extends = false;
  std::vector<const Stmt *> Work = {VD->getInit()};
  while (!Work.empty()) {
    const Stmt *Cur = Work.back();
    Work.pop_back();
    if (const auto *MT = dyn_cast<MaterializeTemporaryExpr>(Cur);
        MT != nullptr && MT->getExtendingDecl() == VD &&
        (MT->getType().isDestructedType() != QualType::DK_none || MT->getType()->isDependentType())) {
      Extends = true;
    }
    for (const Stmt *Child : Cur->children()) {
      if (Child != nullptr) {
        Work.push_back(Child);
      }
    }
  }
  return Extends;
}

// The integer type C holds every value of the integer type T.
bool holdsAll(QualType C, QualType T, const ASTContext &Ctx) {
  if (!C->isIntegerType() || !T->isIntegerType()) {
    return false;
  }
  const unsigned WC = Ctx.getIntWidth(C);
  const unsigned WT = Ctx.getIntWidth(T);
  const bool SC = C->isSignedIntegerType();
  const bool ST = T->isSignedIntegerType();
  if (SC == ST) {
    return WC >= WT;
  }
  return SC && WC > WT;
}

bool sameType(QualType A, QualType B) {
  return A.getCanonicalType().getUnqualifiedType() == B.getCanonicalType().getUnqualifiedType();
}

const DeclRefExpr *refTo(const Expr *E, const VarDecl *VD) {
  const auto *DRE = dyn_cast<DeclRefExpr>(E->IgnoreParenImpCasts());
  return DRE != nullptr && DRE->getDecl() == VD ? DRE : nullptr;
}

bool isOne(const Expr *E, const ASTContext &Ctx) {
  const std::optional<llvm::APSInt> V = cxxr::literalValue(E, Ctx);
  return V && *V == 1;
}

class ForPass : public RecursiveASTVisitor<ForPass> {
public:
  explicit ForPass(cxxr::Session &S) : S(S), Buf(S.SM.getBufferData(S.SM.getMainFileID())) {}

  bool VisitForStmt(ForStmt *F) {
    if (S.SM.isInMainFile(S.SM.getExpansionLoc(F->getBeginLoc()))) {
      Loops.push_back(F);
    }
    return true;
  }

  void run() {
    TraverseDecl(S.Ctx.getTranslationUnitDecl());
    for (const ForStmt *F : Loops) {
      plan(F);
    }
    std::ranges::sort(Edits, [](const Edit &A, const Edit &B) {
      return A.Begin != B.Begin ? A.Begin < B.Begin : A.End > B.End;
    });
    unsigned Pos = 0;
    for (const Edit &X : Edits) {
      if (X.Begin < Pos) {
        continue;
      }
      Pos = X.End;
      const CharSourceRange R = CharSourceRange::getCharRange(loc(X.Begin), loc(X.End));
      if (!S.replace(R, render(X))) {
        S.finding(X.Node->getBeginLoc(), "not rewritten: the edit overlaps another edit");
      }
    }
  }

private:
  struct Edit {
    unsigned Begin;
    unsigned End;
    const Stmt *Node;
  };
  struct RangePlan {
    std::string Decl;
    std::string Init;
  };
  using Span = std::pair<unsigned, unsigned>;
  // Where the parts of a loop are written, all in the main file.
  struct Parts {
    std::optional<Span> Init;
    std::optional<Span> Cond;
    std::optional<Span> Inc;
    std::vector<Span> Steps; // the operands of a built-in comma in the step
    Span Body;
    unsigned RParen;
  };

  cxxr::Session &S;
  llvm::StringRef Buf;
  std::vector<const ForStmt *> Loops;
  std::vector<Edit> Edits;
  std::map<const ForStmt *, RangePlan> Ranges;
  std::set<const ForStmt *> Whiles;
  std::map<const ContinueStmt *, const ForStmt *> Continues;
  std::map<const ForStmt *, Parts> Written;

  [[nodiscard]] SourceLocation loc(unsigned Offset) const {
    return S.SM.getLocForStartOfFile(S.SM.getMainFileID()).getLocWithOffset(static_cast<int>(Offset));
  }

  [[nodiscard]] unsigned column(unsigned Offset) const {
    return S.SM.getColumnNumber(S.SM.getMainFileID(), Offset) - 1;
  }

  // The [begin, end) offsets of a statement in the main file, its trailing
  // `;` included; nullopt inside a macro.
  [[nodiscard]] std::optional<Span> span(const Stmt *St) const {
    const CharSourceRange R = S.fileRange(St->getSourceRange());
    if (R.isInvalid() || !St->getBeginLoc().isFileID() || !St->getEndLoc().isFileID()) {
      return std::nullopt;
    }
    const unsigned B = S.SM.getFileOffset(R.getBegin());
    unsigned E = S.SM.getFileOffset(R.getEnd());
    if (needsSemi(St)) {
      const std::optional<Token> Semi = Lexer::findNextToken(St->getEndLoc(), S.SM, S.LO);
      if (!Semi || !Semi->is(tok::semi) || !Semi->getLocation().isFileID()) {
        return std::nullopt;
      }
      E = S.SM.getFileOffset(Semi->getLocation()) + 1;
    }
    return std::make_pair(B, E);
  }

  // The [begin, end) offsets of an expression, without any `;`.
  [[nodiscard]] std::optional<Span> exprSpan(const Expr *E) const {
    const CharSourceRange R = S.fileRange(E->getSourceRange());
    if (R.isInvalid() || !E->getBeginLoc().isFileID() || !E->getEndLoc().isFileID()) {
      return std::nullopt;
    }
    return std::make_pair(S.SM.getFileOffset(R.getBegin()), S.SM.getFileOffset(R.getEnd()));
  }

  // ---- Deciding --------------------------------------------------------------

  // The parts of a loop, or nullopt when one is written inside a macro.
  std::optional<Parts> parts(const ForStmt *F) const {
    Parts P{};
    const std::optional<Span> Body = span(F->getBody());
    if (!Body || !F->getRParenLoc().isFileID()) {
      return std::nullopt;
    }
    P.Body = *Body;
    P.RParen = S.SM.getFileOffset(F->getRParenLoc()) + 1;
    if (F->getInit() != nullptr) {
      P.Init = span(F->getInit());
      if (!P.Init) {
        return std::nullopt;
      }
    }
    if (F->getCond() != nullptr) {
      P.Cond = exprSpan(F->getCond());
      if (!P.Cond) {
        return std::nullopt;
      }
    }
    if (F->getInc() != nullptr) {
      P.Inc = exprSpan(F->getInc());
      if (!P.Inc) {
        return std::nullopt;
      }
      std::vector<const Expr *> Pieces;
      std::function<void(const Expr *)> Split = [&](const Expr *E) {
        if (const auto *BO = dyn_cast<BinaryOperator>(E); BO != nullptr && BO->getOpcode() == BO_Comma) {
          Split(BO->getLHS());
          Split(BO->getRHS());
          return;
        }
        Pieces.push_back(E);
      };
      Split(F->getInc());
      for (const Expr *E : Pieces) {
        const std::optional<Span> PS = exprSpan(E);
        if (!PS) {
          return std::nullopt;
        }
        P.Steps.push_back(*PS);
      }
    }
    return P;
  }

  void plan(const ForStmt *F) {
    const std::optional<Span> Whole = span(F);
    if (!Whole) {
      S.finding(F->getBeginLoc(), "for loop not rewritten: written inside a macro expansion");
      return;
    }
    const std::optional<Parts> Ps = parts(F);
    if (!Ps) {
      S.finding(F->getBeginLoc(), "for loop not rewritten: part of it is written inside a macro expansion");
      return;
    }
    Written.emplace(F, *Ps);
    if (std::optional<RangePlan> P = rangePlan(F)) {
      Ranges.emplace(F, std::move(*P));
      Edits.push_back(Edit{.Begin = Whole->first, .End = Whole->second, .Node = F});
      return;
    }
    if (F->getConditionVariable() != nullptr) {
      S.finding(F->getBeginLoc(), "for loop kept: its condition declares a variable");
      return;
    }
    std::vector<const ContinueStmt *> Cs;
    collectContinues(F->getBody(), Cs);
    if (Ps->Inc && !Cs.empty()) {
      std::set<std::string> Declared;
      collectNames(F->getBody(), Declared);
      for (const std::string &Name : identifiers(*Ps->Inc)) {
        if (Declared.contains(Name)) {
          S.finding(F->getBeginLoc(), "for loop kept: its step names '" + Name +
                                          "', which a declaration in the body may shadow at a continue");
          return;
        }
      }
      std::vector<const VarDecl *> Vars;
      collectVars(F->getBody(), Vars);
      for (const VarDecl *VD : Vars) {
        if (hasDestruction(VD)) {
          S.finding(F->getBeginLoc(), "for loop kept: '" + VD->getNameAsString() +
                                          "' in the body is destroyed before the step at a continue, "
                                          "after it in a while loop");
          return;
        }
      }
      std::vector<Span> CSpans;
      for (const ContinueStmt *C : Cs) {
        const std::optional<Span> CS = span(C);
        if (!CS) {
          S.finding(C->getBeginLoc(),
                    "for loop not rewritten: a continue is written inside a macro expansion");
          return;
        }
        CSpans.push_back(*CS);
      }
      for (size_t I = 0; I < Cs.size(); ++I) {
        Continues.emplace(Cs[I], F);
        Edits.push_back(Edit{.Begin = CSpans[I].first, .End = CSpans[I].second, .Node = Cs[I]});
      }
    }
    Whiles.insert(F);
    Edits.push_back(Edit{.Begin = Whole->first, .End = Whole->second, .Node = F});
  }

  // The identifiers of a span of the main file, raw-lexed.
  [[nodiscard]] std::vector<std::string> identifiers(Span Sp) const {
    std::vector<std::string> Out;
    const llvm::StringRef Text = Buf.substr(Sp.first, Sp.second - Sp.first);
    Lexer L(loc(Sp.first), S.LO, Text.begin(), Text.begin(), Text.end());
    Token Tok;
    while (!L.LexFromRawLexer(Tok)) {
      if (Tok.is(tok::raw_identifier)) {
        Out.push_back(Tok.getRawIdentifier().str());
      }
    }
    if (Tok.is(tok::raw_identifier)) {
      Out.push_back(Tok.getRawIdentifier().str());
    }
    return Out;
  }

  // The function body a variable belongs to, or null.
  static const Stmt *bodyOf(const VarDecl *VD) {
    const auto *FD = dyn_cast_or_null<FunctionDecl>(VD->getParentFunctionOrMethod());
    return FD != nullptr ? FD->getBody() : nullptr;
  }

  std::optional<RangePlan> rangePlan(const ForStmt *F) {
    const auto *DS = dyn_cast_or_null<DeclStmt>(F->getInit());
    if (DS == nullptr || !DS->isSingleDecl() || F->getCond() == nullptr || F->getInc() == nullptr ||
        F->getConditionVariable() != nullptr) {
      return std::nullopt;
    }
    const auto *VD = dyn_cast<VarDecl>(DS->getSingleDecl());
    if (VD == nullptr || !VD->hasLocalStorage() || VD->getIdentifier() == nullptr ||
        VD->getInit() == nullptr) {
      return std::nullopt;
    }
    const QualType T = VD->getType();
    if (T.isConstQualified() || T.isVolatileQualified() || T->isReferenceType() || T->isDependentType() ||
        !cxxr::isPlainInteger(T) || T->isBooleanType() || T->isAnyCharacterType()) {
      return std::nullopt;
    }
    const std::optional<std::string> TS = cxxr::spellType(T, S.Ctx);
    if (!TS) {
      return std::nullopt;
    }
    // The start.
    const Expr *Init = VD->getInit();
    if (const auto *ILE = dyn_cast<InitListExpr>(Init)) {
      if (ILE->getNumInits() != 1) {
        return std::nullopt;
      }
      Init = ILE->getInit(0);
    }
    if (cxxr::hasEffects(Init, S.Ctx) || !cxxr::refsTo(Init, VD).empty()) {
      return std::nullopt;
    }
    const Expr *A = Init->IgnoreImplicit();
    const std::string AText = S.text(A);
    if (AText.empty()) {
      return std::nullopt;
    }
    std::string Start;
    if (sameType(A->getType(), T)) {
      Start = AText;
    } else if (const std::optional<llvm::APSInt> V = cxxr::literalValue(A, S.Ctx)) {
      const std::optional<std::string> L = cxxr::spellLiteral(*V, T, S.Ctx);
      Start = L ? *L : "static_cast<" + *TS + ">(" + AText + ")";
    } else if (A->getType()->isIntegralOrUnscopedEnumerationType() || A->getType()->isRealFloatingType()) {
      Start = "static_cast<" + *TS + ">(" + AText + ")";
    } else {
      return std::nullopt;
    }
    // The condition: i < b.
    const auto *Cond = dyn_cast<BinaryOperator>(F->getCond()->IgnoreParens());
    if (Cond == nullptr || Cond->getOpcode() != BO_LT || refTo(Cond->getLHS(), VD) == nullptr ||
        !holdsAll(Cond->getLHS()->getType(), T, S.Ctx) || cxxr::refsTo(Cond, VD).size() != 1) {
      return std::nullopt;
    }
    const std::optional<std::string> End = bound(Cond->getRHS(), VD, T, *TS);
    if (!End) {
      return std::nullopt;
    }
    // The step.
    const Expr *Inc = F->getInc()->IgnoreParens();
    bool StepOk = false;
    if (const auto *UO = dyn_cast<UnaryOperator>(Inc)) {
      StepOk = UO->isIncrementOp() && refTo(UO->getSubExpr(), VD) != nullptr;
    } else if (const auto *CA = dyn_cast<CompoundAssignOperator>(Inc)) {
      StepOk = CA->getOpcode() == BO_AddAssign && refTo(CA->getLHS(), VD) != nullptr &&
               isOne(CA->getRHS(), S.Ctx) && cxxr::refsTo(CA, VD).size() == 1;
    } else if (const auto *AS = dyn_cast<BinaryOperator>(Inc);
               AS != nullptr && AS->getOpcode() == BO_Assign) {
      const auto *Add = dyn_cast<BinaryOperator>(AS->getRHS()->IgnoreParenImpCasts());
      StepOk = refTo(AS->getLHS(), VD) != nullptr && Add != nullptr && Add->getOpcode() == BO_Add &&
               refTo(Add->getLHS(), VD) != nullptr && isOne(Add->getRHS(), S.Ctx) &&
               cxxr::refsTo(AS, VD).size() == 2;
    }
    if (!StepOk) {
      return std::nullopt;
    }
    // The body only reads i.
    const Stmt *Body = F->getBody();
    if (S.text(Body).find("decltype") != std::string::npos) {
      return std::nullopt;
    }
    for (const DeclRefExpr *Ref : cxxr::refsTo(Body, VD)) {
      if (Ref->refersToEnclosingVariableOrCapture() || !cxxr::isPureRead(Ref, S)) {
        return std::nullopt;
      }
    }
    if (hasCapture(Body, VD)) {
      return std::nullopt;
    }
    return RangePlan{.Decl = "const " + *TS + " " + VD->getName().str(),
                     .Init = "cb::range(" + Start + ", " + *End + ")"};
  }

  // Whether a lambda in S captures VD.
  static bool hasCapture(const Stmt *St, const VarDecl *VD) {
    if (St == nullptr) {
      return false;
    }
    if (const auto *L = dyn_cast<LambdaExpr>(St)) {
      for (const LambdaCapture &C : L->captures()) {
        if (C.capturesVariable() && C.getCapturedVar() == VD) {
          return true;
        }
      }
    }
    return std::ranges::any_of(St->children(), [&](const Stmt *C) { return hasCapture(C, VD); });
  }

  // The end of the range: b as written when it is a variable of type T that
  // cannot change, or the value of a constant b, spelled in T.
  std::optional<std::string> bound(const Expr *RHS, const VarDecl *VD, QualType T, const std::string &TS) {
    const Expr *B = RHS->IgnoreParenImpCasts();
    if (!cxxr::refsTo(B, VD).empty()) {
      return std::nullopt;
    }
    std::string BText = S.text(B);
    if (BText.empty()) {
      return std::nullopt;
    }
    Expr::EvalResult R;
    if (!cxxr::hasEffects(RHS, S.Ctx) && RHS->EvaluateAsInt(R, S.Ctx)) {
      const llvm::APSInt V = R.Val.getInt();
      if (cxxr::literalValue(B, S.Ctx)) {
        return cxxr::spellLiteral(V, T, S.Ctx);
      }
      if (!cxxr::spellLiteral(V, T, S.Ctx)) {
        return std::nullopt;
      }
      return sameType(B->getType(), T) ? BText : "static_cast<" + TS + ">(" + BText + ")";
    }
    const auto *DRE = dyn_cast<DeclRefExpr>(B);
    if (DRE == nullptr || DRE->refersToEnclosingVariableOrCapture()) {
      return std::nullopt;
    }
    const auto *BV = dyn_cast<VarDecl>(DRE->getDecl());
    if (BV == nullptr) {
      return std::nullopt;
    }
    const QualType BT = BV->getType();
    if (BT->isReferenceType() || BT.isVolatileQualified() || !sameType(BT, T)) {
      return std::nullopt;
    }
    if (BT.isConstQualified()) {
      return BText;
    }
    if (!BV->hasLocalStorage()) {
      return std::nullopt;
    }
    const Stmt *FB = bodyOf(BV);
    if (FB == nullptr || cxxr::isModifiedOrEscapes(BV, FB, S) || hasCapture(FB, BV)) {
      return std::nullopt;
    }
    return BText;
  }

  // ---- Rendering -------------------------------------------------------------

  // The text of [Begin, End) with every edit inside it rendered.
  std::string rebuild(unsigned Begin, unsigned End) {
    std::string Out;
    unsigned Pos = Begin;
    for (const Edit &X : Edits) {
      if (X.Begin < Pos || X.End > End) {
        continue;
      }
      Out += Buf.substr(Pos, X.Begin - Pos).str();
      Out += render(X);
      Pos = X.End;
    }
    Out += Buf.substr(Pos, End - Pos).str();
    return Out;
  }

  std::string rebuild(Span Sp) { return rebuild(Sp.first, Sp.second); }

  std::string render(const Edit &X) {
    if (const auto *C = dyn_cast<ContinueStmt>(X.Node)) {
      std::string Out = "{ ";
      for (const std::string &Step : steps(Continues.at(C))) {
        Out += Step + "; ";
      }
      return Out + "continue; }";
    }
    const auto *F = cast<ForStmt>(X.Node);
    if (const auto It = Ranges.find(F); It != Ranges.end()) {
      S.ensureRuntime();
      const Parts &P = Written.at(F);
      return "for (" + It->second.Decl + " : " + It->second.Init + ")" +
             Buf.substr(P.RParen, P.Body.first - P.RParen).str() + rebuild(P.Body);
    }
    return renderWhile(F, X.Begin);
  }

  // The statements of the step: the operands of a built-in comma, in order.
  std::vector<std::string> steps(const ForStmt *F) {
    std::vector<std::string> Out;
    for (const Span &Sp : Written.at(F).Steps) {
      Out.push_back(rebuild(Sp));
    }
    return Out;
  }

  [[nodiscard]] std::string lineIndent(unsigned Offset) const {
    unsigned Start = Offset - column(Offset);
    std::string Ind;
    while (Start < Buf.size() && (Buf[Start] == ' ' || Buf[Start] == '\t')) {
      Ind += Buf[Start++];
    }
    return Ind;
  }

  // Text whose first character sits at column FirstCol, re-indented so its
  // first line starts at To and every other line keeps its indentation
  // relative to the first; leading and trailing blank lines dropped. Each
  // line of the result ends with a newline.
  static std::string reindent(const std::string &Text, unsigned FirstCol, const std::string &To) {
    llvm::SmallVector<llvm::StringRef, 16> Lines;
    llvm::StringRef(Text).split(Lines, '\n');
    auto Blank = [](llvm::StringRef L) { return L.trim().empty(); };
    size_t First = 0;
    while (First < Lines.size() && Blank(Lines[First])) {
      ++First;
    }
    size_t Last = Lines.size();
    while (Last > First && Blank(Lines[Last - 1])) {
      --Last;
    }
    if (First == Last) {
      return "";
    }
    auto Lead = [](llvm::StringRef L) { return static_cast<unsigned>(L.size() - L.ltrim(" \t").size()); };
    const unsigned Base = (First == 0 ? FirstCol : 0) + Lead(Lines[First]);
    // A raw string or a line continuation may span lines: their text is
    // kept as it is.
    const bool Verbatim = Text.find("R\"") != std::string::npos || Text.find("\\\n") != std::string::npos;
    std::string Out;
    for (size_t I = First; I < Last; ++I) {
      const llvm::StringRef L = Lines[I].rtrim();
      if (I == First) {
        Out += To + L.ltrim().str() + "\n";
      } else if (Verbatim) {
        Out += Lines[I].str() + "\n";
      } else if (L.empty()) {
        Out += "\n";
      } else {
        const unsigned W = Lead(L);
        Out += To + std::string(W > Base ? W - Base : 0, ' ') + L.ltrim().str() + "\n";
      }
    }
    return Out;
  }

  std::string renderWhile(const ForStmt *F, unsigned Begin) {
    const std::string Ind = lineIndent(Begin);
    const std::string In1 = Ind + "  ";
    const std::string In2 = Ind + "    ";
    std::string Out = "{\n";
    const Parts &P = Written.at(F);
    if (P.Init) {
      const std::string InitText = rebuild(*P.Init);
      llvm::StringRef I = llvm::StringRef(InitText).rtrim();
      I.consume_back(";");
      Out += In1 + I.rtrim().str() + ";\n";
    }
    const std::string Cond = P.Cond ? rebuild(*P.Cond) : "true";
    Out += In1 + "while (" + Cond + ") {\n";
    const Stmt *Body = F->getBody();
    std::string Interior;
    unsigned FirstCol = 0;
    bool Declares = false;
    if (const auto *CS = dyn_cast<CompoundStmt>(Body)) {
      const unsigned L = S.SM.getFileOffset(CS->getLBracLoc());
      const unsigned R = S.SM.getFileOffset(CS->getRBracLoc());
      Interior = rebuild(L + 1, R);
      FirstCol = column(L) + 1;
      for (const Stmt *C : CS->body()) {
        while (isa<LabelStmt, AttributedStmt>(C)) {
          C = isa<LabelStmt>(C) ? cast<LabelStmt>(C)->getSubStmt() : cast<AttributedStmt>(C)->getSubStmt();
        }
        Declares = Declares || isa<DeclStmt>(C);
      }
    } else if (!isa<NullStmt>(Body)) {
      Interior = rebuild(P.Body);
      FirstCol = column(P.Body.first);
      Declares = isa<DeclStmt>(Body);
    }
    if (Declares) {
      Out += In2 + "{\n" + reindent(Interior, FirstCol, In2 + "  ") + In2 + "}\n";
    } else {
      Out += reindent(Interior, FirstCol, In2);
    }
    for (const std::string &Step : steps(F)) {
      Out += In2 + Step + ";\n";
    }
    return Out + In1 + "}\n" + Ind + "}";
  }
};

void run(cxxr::Session &S) {
  ForPass P(S);
  P.run();
}

const cxxr::RegisterPass Reg("for", "C-style for loops -> cb::range loops or while loops", run);

} // namespace
