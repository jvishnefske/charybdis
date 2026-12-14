// Pass incdec: `++`, `--` and compound assignment become plain assignments
// (docs/bijection.md section 7, R-CXX-SIDE-EFFECT; docs/cxx-passes.md).
//
// (a) Where the value is discarded (an expression statement, a for loop's
// init or step, an operand of a comma whose value is discarded):
// `i++` / `++i` -> `i = i + 1`, `i--` / `--i` -> `i = i - 1`, and
// `E1 op= E2` -> `E1 = E1 op (E2)` for the built-in operators on arithmetic
// operands (and pointers for ++, --, +=, -=). Proof: [expr.ass]/6 defines
// `E1 op= E2` as `E1 = E1 op E2` except that E1 is evaluated once, and
// [expr.pre.incr], [expr.post.incr] define `++E` as `E += 1` and `E++` (value
// discarded) the same way. The implicit conversions are the same in both
// spellings (`short s; s += 1` and `s = s + 1` both compute in int and
// convert back). E1 is evaluated twice instead of once, so E1 must have no
// effect: a variable, a member, `*p`, an element `a[i]` of a built-in array
// or of a std::vector / array / span / deque / string with an effect-free
// index (their operator[] only computes a reference). E2 must have no effect
// either (else E1's second evaluation could see it), unless the compound
// assignment is a whole statement in a block: then E2 is evaluated first
// into `const T tN = E2;` on the line before (since C++17 E2 is sequenced
// before E1, so evaluating it first is what the original does) and the
// statement becomes `E1 = E1 op tN;`. tN is a name no token of the
// translation unit uses. A compound assignment whose E2 has temporaries with
// destructors is not hoisted (they would be destroyed before the store).
//
// (b) Inside an expression (`a[i++] = x;`, `return v[--n];`, `f(i++)`), the
// increment of a local variable i is moved out of the statement when all of
// these hold: i is a non-static local or by-value parameter of arithmetic or
// pointer type; every use of i in its function is a read, the operand of
// ++/--, or the target of an assignment whose value is only read, and no
// lambda captures it, so its address never escapes; i is named nowhere else
// in the statement; the ++/-- is not under &&, ||, ?:, a comma or an
// unevaluated operand (it is evaluated exactly once whenever the statement
// is); the statement is an expression statement, a return or a declaration
// of non-static locals, directly in a block; the function has no try block
// and is no coroutine. Then `++i` becomes `i` after a line `i = i + 1;`
// before the statement; `i++` becomes `i` with `i = i + 1;` after an
// expression statement, or `tN` after the lines `const T tN = i;
// i = i + 1;` before a return or a declaration. Proof: nothing in the
// statement can observe or modify i (it is named once and no pointer or
// reference to it exists), so moving its update across the other operands'
// evaluation is invisible; if an operand throws, the function is left (no
// try block) and i, which no destructor can reach, is gone.
//
// Everything else of the pass's concern is refused with a finding
// [RW-CXX-INCDEC]. Class types (iterators, overloaded operators) are not
// the pass's concern and are left alone silently.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"

#include "clang/AST/ExprCXX.h"
#include "clang/AST/ParentMapContext.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/AST/StmtCXX.h"

#include <algorithm>
#include <cstdint>
#include <map>
#include <set>

using namespace clang;

namespace {

// The parent of a node, or an empty node.
DynTypedNode parentOf(const DynTypedNode &N, ASTContext &Ctx) {
  const DynTypedNodeList Ps = Ctx.getParents(N);
  return Ps.empty() ? DynTypedNode() : Ps[0];
}

const Stmt *parentStmtOf(const Stmt *S, ASTContext &Ctx) {
  return parentOf(DynTypedNode::create(*S), Ctx).get<Stmt>();
}

// The parent of E above any parentheses, and the child of it on E's path.
std::pair<const Stmt *, const Stmt *> parentAboveParens(const Stmt *E, ASTContext &Ctx) {
  const Stmt *Child = E;
  const Stmt *P = parentStmtOf(E, Ctx);
  while (P != nullptr && isa<ParenExpr>(P)) {
    Child = P;
    P = parentStmtOf(P, Ctx);
  }
  return {P, Child};
}

// Whether S is a statement in a statement position of its parent P.
bool isStatementOf(const Stmt *S, const Stmt *P) {
  if (isa<CompoundStmt>(P)) {
    return true;
  }
  if (const auto *If = dyn_cast<IfStmt>(P)) {
    return S == If->getThen() || S == If->getElse();
  }
  if (const auto *W = dyn_cast<WhileStmt>(P)) {
    return S == W->getBody();
  }
  if (const auto *D = dyn_cast<DoStmt>(P)) {
    return S == D->getBody();
  }
  if (const auto *Sw = dyn_cast<SwitchStmt>(P)) {
    return S == Sw->getBody();
  }
  if (const auto *R = dyn_cast<CXXForRangeStmt>(P)) {
    return S == R->getBody();
  }
  if (const auto *F = dyn_cast<ForStmt>(P)) {
    return S == F->getBody() || S == F->getInc() || S == F->getInit();
  }
  if (const auto *L = dyn_cast<LabelStmt>(P)) {
    return S == L->getSubStmt();
  }
  if (const auto *C = dyn_cast<SwitchCase>(P)) {
    return S == C->getSubStmt();
  }
  if (const auto *A = dyn_cast<AttributedStmt>(P)) {
    return S == A->getSubStmt();
  }
  return false;
}

// Whether the value of E is discarded.
bool discarded(const Expr *E, ASTContext &Ctx) {
  const auto [P, Child] = parentAboveParens(E, Ctx);
  if (P == nullptr) {
    return false;
  }
  if (const auto *BO = dyn_cast<BinaryOperator>(P); BO != nullptr && BO->getOpcode() == BO_Comma) {
    return Child == BO->getLHS() || discarded(BO, Ctx);
  }
  return !isa<Expr>(P) && isStatementOf(Child, P);
}

// The std containers whose operator[] only computes a reference.
bool isPlainSubscript(const CXXOperatorCallExpr *OC) {
  if (OC->getOperator() != OO_Subscript || OC->getNumArgs() != 2) {
    return false;
  }
  const CXXRecordDecl *RD = OC->getArg(0)->getType()->getAsCXXRecordDecl();
  if (RD == nullptr || !RD->isInStdNamespace() || RD->getIdentifier() == nullptr) {
    return false;
  }
  static const std::set<std::string> Names = {"vector", "array", "span", "deque", "basic_string"};
  return Names.contains(RD->getName().str());
}

// Whether evaluating E has no effect, counting the nodes in Moved (whose
// update the pass moves out of the statement) as plain reads.
bool pureAfter(const Expr *E, const std::set<const Expr *> &Moved, const ASTContext &Ctx) {
  if (Moved.contains(E) || !cxxr::hasEffects(E, Ctx)) {
    return true;
  }
  auto Pure = [&](const Expr *X) { return pureAfter(X, Moved, Ctx); };
  if (const auto *P = dyn_cast<ParenExpr>(E)) {
    return Pure(P->getSubExpr());
  }
  if (const auto *ICE = dyn_cast<ImplicitCastExpr>(E)) {
    if (ICE->getCastKind() == CK_UserDefinedConversion || ICE->getCastKind() == CK_ConstructorConversion ||
        (ICE->getCastKind() == CK_LValueToRValue && ICE->getSubExpr()->getType().isVolatileQualified())) {
      return false;
    }
    return Pure(ICE->getSubExpr());
  }
  if (const auto *ME = dyn_cast<MemberExpr>(E)) {
    return isa<FieldDecl>(ME->getMemberDecl()) && Pure(ME->getBase());
  }
  if (const auto *AS = dyn_cast<ArraySubscriptExpr>(E)) {
    return Pure(AS->getBase()) && Pure(AS->getIdx());
  }
  if (const auto *UO = dyn_cast<UnaryOperator>(E)) {
    return !UO->isIncrementDecrementOp() && Pure(UO->getSubExpr());
  }
  if (const auto *BO = dyn_cast<BinaryOperator>(E)) {
    return !BO->isAssignmentOp() && Pure(BO->getLHS()) && Pure(BO->getRHS());
  }
  if (const auto *CO = dyn_cast<ConditionalOperator>(E)) {
    return Pure(CO->getCond()) && Pure(CO->getTrueExpr()) && Pure(CO->getFalseExpr());
  }
  if (const auto *OC = dyn_cast<CXXOperatorCallExpr>(E)) {
    return isPlainSubscript(OC) && Pure(OC->getArg(0)) && Pure(OC->getArg(1));
  }
  return false;
}

bool isStepType(QualType T) {
  return (T->isIntegerType() && !T->isBooleanType() && !T->isEnumeralType()) || T->isRealFloatingType() ||
         (T->isPointerType() && !T->getPointeeType()->isFunctionType());
}

bool containsTry(const Stmt *S) {
  if (S == nullptr) {
    return false;
  }
  if (isa<CXXTryStmt, CoroutineBodyStmt>(S)) {
    return true;
  }
  return std::ranges::any_of(S->children(), [](const Stmt *C) { return containsTry(C); });
}

bool hasCapture(const Stmt *St, const VarDecl *VD) {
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

// Whether an expression that designates a variable (an assignment, a
// prefix increment) is used only for its value: discarded, or read.
bool resultOnlyRead(const Expr *E, ASTContext &Ctx) {
  const auto [P, Child] = parentAboveParens(E, Ctx);
  if (P == nullptr) {
    return false;
  }
  if (const auto *ICE = dyn_cast<ImplicitCastExpr>(P)) {
    return ICE->getCastKind() == CK_LValueToRValue;
  }
  if (const auto *BO = dyn_cast<BinaryOperator>(P); BO != nullptr && BO->getOpcode() == BO_Comma) {
    return Child == BO->getLHS() || resultOnlyRead(BO, Ctx);
  }
  return !isa<Expr>(P) && isStatementOf(Child, P);
}

std::string opSpelling(BinaryOperatorKind K) {
  return BinaryOperator::getOpcodeStr(BinaryOperator::getOpForCompoundAssignment(K)).str();
}

// Whether the text of E needs parentheses as the right operand of a binary
// operator.
bool needsParens(const Expr *E) {
  E = E->IgnoreImplicit();
  if (isa<UnaryOperator>(E)) {
    return false;
  }
  return !isa<DeclRefExpr, IntegerLiteral, FloatingLiteral, CharacterLiteral, CXXBoolLiteralExpr, ParenExpr,
              CallExpr, ArraySubscriptExpr, MemberExpr, CXXNamedCastExpr>(E);
}

class IncDecPass : public RecursiveASTVisitor<IncDecPass> {
public:
  explicit IncDecPass(cxxr::Session &S) : S(S), Buf(S.SM.getBufferData(S.SM.getMainFileID())) {}

  bool VisitFunctionDecl(FunctionDecl *FD) {
    if (FD->doesThisDeclarationHaveABody() && FD->getBody() != nullptr && S.inMainFile(FD)) {
      Bodies.push_back(FD->getBody());
    }
    return true;
  }

  void run() {
    TraverseDecl(S.Ctx.getTranslationUnitDecl());
    std::ranges::sort(Bodies, [&](const Stmt *A, const Stmt *B) {
      return S.SM.isBeforeInTranslationUnit(A->getBeginLoc(), B->getBeginLoc());
    });
    SourceLocation End;
    for (const Stmt *Body : Bodies) {
      if (End.isValid() && !S.SM.isBeforeInTranslationUnit(End, Body->getBeginLoc())) {
        continue; // a local class's method, inside a body already done
      }
      End = Body->getEndLoc();
      function(Body);
    }
  }

private:
  enum class Kind : std::uint8_t { Assign, Hoist, Read, Temp };
  struct Decision {
    Kind K;
    std::string Name; // the variable for Read / Temp
    std::string Temp; // tN for Hoist / Temp
  };
  struct Unit {
    std::vector<std::string> Pre;  // statements before
    const Expr *HoistOf = nullptr; // E2 of a hoisted compound assignment
    std::string HoistType;         // its type
    std::string HoistName;         // its name
    std::vector<std::string> Post; // statements after
  };

  cxxr::Session &S;
  llvm::StringRef Buf;
  std::vector<const Stmt *> Bodies;
  std::map<const Stmt *, Decision> Decisions;
  std::map<const Stmt *, Unit> Units;
  std::set<std::string> Taken;
  const Stmt *Bypass = nullptr;

  void collect(const Stmt *St, std::vector<const Expr *> &Out) {
    if (St == nullptr) {
      return;
    }
    if (const auto *UO = dyn_cast<UnaryOperator>(St); UO != nullptr && UO->isIncrementDecrementOp()) {
      Out.push_back(UO);
    } else if (const auto *CA = dyn_cast<CompoundAssignOperator>(St)) {
      Out.push_back(CA);
    }
    for (const Stmt *C : St->children()) {
      collect(C, Out);
    }
  }

  std::string fresh() {
    for (unsigned N = 1;; ++N) {
      std::string Name = "t" + std::to_string(N);
      if (!Taken.contains(Name) && S.Ctx.Idents.find(Name) == S.Ctx.Idents.end()) {
        Taken.insert(Name);
        return Name;
      }
    }
  }

  // The statement whose full expression holds E, or null with the reason.
  std::pair<const Stmt *, std::string> unitOf(const Expr *E) {
    DynTypedNode Cur = DynTypedNode::create(*static_cast<const Stmt *>(E));
    while (true) {
      const DynTypedNode P = parentOf(Cur, S.Ctx);
      if (const auto *VD = P.get<VarDecl>()) {
        const auto *DS = parentOf(P, S.Ctx).get<DeclStmt>();
        if (DS == nullptr || !VD->hasLocalStorage()) {
          return {nullptr, "not in the initializer of a local variable declaration"};
        }
        return {DS, ""};
      }
      const Stmt *PS = P.get<Stmt>();
      if (PS == nullptr) {
        return {nullptr, "not inside a statement"};
      }
      const Stmt *CS = Cur.get<Stmt>();
      if (const auto *BO = dyn_cast<BinaryOperator>(PS);
          BO != nullptr && (BO->isLogicalOp() || BO->getOpcode() == BO_Comma)) {
        return {nullptr, "evaluated conditionally or in sequence (under &&, || or a comma)"};
      }
      if (isa<AbstractConditionalOperator>(PS)) {
        return {nullptr, "evaluated conditionally (under ?:)"};
      }
      if (isa<UnaryExprOrTypeTraitExpr, CXXTypeidExpr, CXXNoexceptExpr>(PS)) {
        return {nullptr, "in an unevaluated operand"};
      }
      if (isa<LambdaExpr, StmtExpr>(PS)) {
        return {nullptr, "not inside a statement"};
      }
      if (isa<ReturnStmt>(PS)) {
        return {PS, ""};
      }
      if (!isa<Expr>(PS)) {
        if (isa<CompoundStmt>(PS)) {
          return {CS, ""};
        }
        return {nullptr, "not a statement of a block, a return or a declaration"};
      }
      Cur = P;
    }
  }

  // Whether the only uses of V in its function read it, increment it or
  // assign it, and nothing captures it.
  bool confined(const VarDecl *V) {
    const auto *FD = dyn_cast_or_null<FunctionDecl>(V->getParentFunctionOrMethod());
    const Stmt *Body = FD != nullptr ? FD->getBody() : nullptr;
    if (Body == nullptr || hasCapture(Body, V)) {
      return false;
    }
    return std::ranges::all_of(cxxr::refsTo(Body, V), [&](const DeclRefExpr *Ref) {
      if (Ref->refersToEnclosingVariableOrCapture()) {
        return false;
      }
      if (cxxr::isPureRead(Ref, S)) {
        return true;
      }
      const auto [P, Child] = parentAboveParens(Ref, S.Ctx);
      if (const auto *UO = dyn_cast_or_null<UnaryOperator>(P);
          UO != nullptr && UO->isIncrementDecrementOp()) {
        return UO->isPostfix() || resultOnlyRead(UO, S.Ctx);
      }
      if (const auto *BO = dyn_cast_or_null<BinaryOperator>(P);
          BO != nullptr && BO->isAssignmentOp() && BO->getLHS() == Child) {
        return resultOnlyRead(BO, S.Ctx);
      }
      return false;
    });
  }

  // Part (b) for one ++/-- used as a value; a finding when refused.
  void moveOut(const UnaryOperator *UO, const Stmt *FuncBody) {
    auto Refuse = [&](const std::string &Why) {
      S.finding(UO->getBeginLoc(), "increment kept inside the expression: " + Why);
    };
    const auto *DRE = dyn_cast<DeclRefExpr>(UO->getSubExpr()->IgnoreParens());
    const auto *V = DRE != nullptr ? dyn_cast<VarDecl>(DRE->getDecl()) : nullptr;
    if (V == nullptr || !V->hasLocalStorage() || V->getType()->isReferenceType() ||
        V->getType().isVolatileQualified() || V->getIdentifier() == nullptr) {
      Refuse("its operand is not a local variable");
      return;
    }
    const auto [U, Why] = unitOf(UO);
    if (U == nullptr) {
      Refuse(Why);
      return;
    }
    if (!isa_and_nonnull<CompoundStmt>(parentStmtOf(U, S.Ctx))) {
      Refuse("the statement is not directly in a block");
      return;
    }
    if (const auto *DS = dyn_cast<DeclStmt>(U)) {
      for (const Decl *D : DS->decls()) {
        if (D == V) {
          Refuse("'" + V->getNameAsString() + "' is declared in the same declaration");
          return;
        }
        if (const auto *VD = dyn_cast<VarDecl>(D); VD == nullptr || !VD->hasLocalStorage()) {
          Refuse("the declaration declares something other than a non-static local");
          return;
        }
      }
    }
    if (cxxr::refsTo(U, V).size() != 1) {
      Refuse("'" + V->getNameAsString() + "' is named elsewhere in the statement");
      return;
    }
    if (!confined(V)) {
      Refuse("the address of '" + V->getNameAsString() + "' may escape");
      return;
    }
    if (containsTry(FuncBody)) {
      Refuse("the function has a try block or is a coroutine");
      return;
    }
    const std::string Name = V->getName().str();
    const std::string Update = Name + " = " + Name + (UO->isIncrementOp() ? " + 1;" : " - 1;");
    const bool NeedsTemp = UO->isPostfix() && !isa<Expr>(U);
    const std::optional<std::string> T = cxxr::spellType(V->getType().getUnqualifiedType(), S.Ctx);
    if (NeedsTemp && !T) {
      Refuse("the type of '" + Name + "' has no spelling");
      return;
    }
    Unit &Un = Units[U];
    if (UO->isPrefix()) {
      Un.Pre.push_back(Update);
      Decisions[UO] = Decision{.K = Kind::Read, .Name = Name, .Temp = ""};
    } else if (isa<Expr>(U)) {
      Un.Post.push_back(Update);
      Decisions[UO] = Decision{.K = Kind::Read, .Name = Name, .Temp = ""};
    } else {
      S.ensureRuntime();
      const std::string Temp = fresh();
      Un.Pre.push_back("const " + T.value_or("") + " " + Temp + " = " + Name + ";");
      Un.Pre.push_back(Update);
      Decisions[UO] = Decision{.K = Kind::Read, .Name = Name, .Temp = Temp};
    }
  }

  // Part (a) for one ++/-- or compound assignment whose value is discarded.
  void assign(const Expr *E, const std::set<const Expr *> &Moved) {
    const auto *UO = dyn_cast<UnaryOperator>(E);
    const auto *CA = dyn_cast<CompoundAssignOperator>(E);
    const Expr *E1 = UO != nullptr ? UO->getSubExpr() : CA->getLHS();
    if (!pureAfter(E1, {}, S.Ctx)) {
      S.finding(E->getBeginLoc(), "kept: evaluating its operand twice may repeat an effect");
      return;
    }
    if (UO != nullptr || pureAfter(CA->getRHS(), Moved, S.Ctx)) {
      Decisions[E] = Decision{.K = Kind::Assign, .Name = "", .Temp = ""};
      return;
    }
    // Hoist E2 into a constant before the statement.
    const Expr *Top = E;
    const Stmt *P = parentStmtOf(Top, S.Ctx);
    while (P != nullptr && isa<ParenExpr>(P)) {
      Top = cast<Expr>(P);
      P = parentStmtOf(P, S.Ctx);
    }
    if (!isa_and_nonnull<CompoundStmt>(P)) {
      S.finding(E->getBeginLoc(),
                "kept: its right operand has side effects and it is not a whole statement in a block");
      return;
    }
    const QualType T2 = CA->getRHS()->IgnoreImpCasts()->getType();
    const std::optional<std::string> T = cxxr::spellType(T2.getUnqualifiedType(), S.Ctx);
    if (!T || T2->isRecordType()) {
      S.finding(E->getBeginLoc(), "kept: the type of its right operand has no spelling");
      return;
    }
    S.ensureRuntime();
    Unit &Un = Units[Top];
    Un.HoistOf = CA->getRHS();
    Un.HoistType = *T;
    Un.HoistName = fresh();
    Decisions[E] = Decision{.K = Kind::Hoist, .Name = "", .Temp = Un.HoistName};
  }

  void function(const Stmt *Body) {
    std::vector<const Expr *> Nodes;
    collect(Body, Nodes);
    std::vector<const Expr *> Discarded;
    for (const Expr *E : Nodes) {
      if (!S.SM.isInMainFile(S.SM.getExpansionLoc(E->getBeginLoc()))) {
        continue;
      }
      const Expr *Op = isa<UnaryOperator>(E) ? cast<UnaryOperator>(E)->getSubExpr()
                                             : cast<CompoundAssignOperator>(E)->getLHS();
      if (E->isTypeDependent() || E->isValueDependent() || Op->getType()->isDependentType()) {
        S.finding(E->getBeginLoc(), "kept: inside a template");
        continue;
      }
      const QualType T = Op->getType();
      if (isa<UnaryOperator>(E) ? !isStepType(T)
                                : !(T->isArithmeticType() || (T->isPointerType() && isStepType(T)))) {
        S.finding(E->getBeginLoc(), "kept: the operand's type is not an integer, floating or pointer type");
        continue;
      }
      if (const auto *CA = dyn_cast<CompoundAssignOperator>(E); CA != nullptr && T->isPointerType() &&
                                                                CA->getOpcode() != BO_AddAssign &&
                                                                CA->getOpcode() != BO_SubAssign) {
        S.finding(E->getBeginLoc(), "kept: compound assignment on a pointer");
        continue;
      }
      if (discarded(E, S.Ctx)) {
        Discarded.push_back(E);
      } else if (const auto *UO = dyn_cast<UnaryOperator>(E)) {
        moveOut(UO, S.enclosingFunction(E) != nullptr ? S.enclosingFunction(E)->getBody() : Body);
      } else {
        S.finding(E->getBeginLoc(), "kept: compound assignment used as a value");
      }
    }
    std::set<const Expr *> Moved;
    for (const auto &[N, D] : Decisions) {
      Moved.insert(cast<Expr>(N));
    }
    for (const Expr *E : Discarded) {
      assign(E, Moved);
    }
    if (Decisions.empty()) {
      return;
    }
    cxxr::Rebuilder R(S, [this](const Stmt *N, cxxr::Rebuilder &Rb) { return override(N, Rb); });
    R.apply(Body);
    Decisions.clear();
    Units.clear();
  }

  [[nodiscard]] std::string indentOf(const Stmt *U) const {
    const unsigned Off = S.SM.getFileOffset(S.SM.getExpansionLoc(U->getBeginLoc()));
    const unsigned Col = S.SM.getColumnNumber(S.SM.getMainFileID(), Off) - 1;
    const llvm::StringRef Lead = Buf.substr(Off - Col, Col);
    if (!Lead.trim().empty()) {
      return " ";
    }
    return "\n" + Lead.str();
  }

  std::optional<std::string> override(const Stmt *N, cxxr::Rebuilder &R) {
    if (const auto It = Units.find(N); It != Units.end() && N != Bypass) {
      const Stmt *Saved = Bypass;
      Bypass = N;
      const std::optional<std::string> Body = R.text(N);
      Bypass = Saved;
      if (!Body) {
        return std::nullopt;
      }
      const Unit &Un = It->second;
      const std::string Sep = indentOf(N);
      std::string Out;
      for (const std::string &P : Un.Pre) {
        Out += P + Sep;
      }
      if (Un.HoistOf != nullptr) {
        const std::optional<std::string> E2 = R.text(Un.HoistOf);
        if (!E2) {
          return std::nullopt;
        }
        Out += "const " + Un.HoistType + " " + Un.HoistName + " = " + *E2 + ";" + Sep;
      }
      Out += *Body;
      // Each post statement follows the `;` added before it; the last one
      // takes the statement's own `;`.
      for (const std::string &P : Un.Post) {
        Out += ";" + Sep + llvm::StringRef(P).drop_back().str();
      }
      return Out;
    }
    const auto It = Decisions.find(N);
    if (It == Decisions.end()) {
      return std::nullopt;
    }
    const Decision &D = It->second;
    if (D.K == Kind::Read) {
      return D.Temp.empty() ? D.Name : D.Temp;
    }
    if (const auto *UO = dyn_cast<UnaryOperator>(N)) {
      const std::optional<std::string> E1 = R.text(UO->getSubExpr());
      if (!E1) {
        return std::nullopt;
      }
      return *E1 + " = " + *E1 + (UO->isIncrementOp() ? " + 1" : " - 1");
    }
    const auto *CA = cast<CompoundAssignOperator>(N);
    const std::optional<std::string> E1 = R.text(CA->getLHS());
    if (!E1) {
      return std::nullopt;
    }
    std::string E2;
    if (D.K == Kind::Hoist) {
      E2 = D.Temp;
    } else {
      const std::optional<std::string> T = R.text(CA->getRHS());
      if (!T) {
        return std::nullopt;
      }
      E2 = needsParens(CA->getRHS()) ? "(" + *T + ")" : *T;
    }
    return *E1 + " = " + *E1 + " " + opSpelling(CA->getOpcode()) + " " + E2;
  }
};

void run(cxxr::Session &S) {
  IncDecPass P(S);
  P.run();
}

const cxxr::RegisterPass Reg("incdec", "++, -- and compound assignment -> plain assignment statements", run);

} // namespace
