// Pass arith: the raw integer operators become the runtime's helpers with
// C++'s semantics made explicit (docs/cxx-passes.md).
//
// For an operator whose operands, after C++'s promotions and usual
// arithmetic conversions, have type T (int, unsigned, long or unsigned
// long; narrow operands are promoted to int first, as C++ does):
//
//   signed T:    a + b  a - b  a * b  a / b  a % b   -> cb::add sub mul div rem
//   unsigned T:  a + b  a - b  a * b                 -> cb::wrapping_add sub mul
//                a / b  a % b                        -> cb::div rem
//   any T:       a << b  a >> b                      -> cb::shl shr
//                a & b  a | b  a ^ b  ~a             -> cb::bit_and bit_or bit_xor bit_not
//   -a           signed -> cb::neg, unsigned -> cb::wrapping_neg
//
// Every operand whose type is not T is converted explicitly
// (static_cast<T>, or a literal of type T when the operand is a literal
// that T holds), so the helper computes in exactly the type C++ computes
// in. Then each helper returns C++'s value whenever C++ defines one: signed
// + - * are exact when they do not overflow, and overflow is undefined;
// unsigned + - * and unary minus wrap modulo 2^N in both; / and % truncate
// toward zero in both and are undefined for a zero divisor and for MIN / -1;
// shifts are defined since C++20 as multiplication / floor division by 2^b
// modulo 2^N, undefined for a negative count or one not below the width of
// the promoted left operand; -MIN is undefined. The helpers abort exactly
// in those undefined cases (charybdis.hpp), so the rewrite only changes
// executions the original makes undefined. Comparisons keep their operator;
// operands of different types get the conversion C++ applies written out.
// Evaluation order: the operands of an operator and the arguments of a call
// are both unsequenced / indeterminately sequenced, so the set of allowed
// orders does not grow.
//
// Left alone, with a finding: compound assignments and ++/-- (the incdec
// pass rewrites them as statements), arithmetic on long long, and
// dependent arithmetic in templates (with T = int8_t, `a + b` computes in
// int, which cb::add<int8_t> would not). Unevaluated operands and constant
// expressions (case labels, array bounds, template arguments) are not
// touched.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"

#include "clang/AST/Expr.h"
#include "clang/AST/ExprCXX.h"

#include <algorithm>

using namespace clang;

namespace {

bool isLongLong(QualType T) {
  const auto *B = dyn_cast<BuiltinType>(T.getCanonicalType());
  return B != nullptr && (B->getKind() == BuiltinType::LongLong || B->getKind() == BuiltinType::ULongLong);
}

const char *helper(BinaryOperatorKind Op, bool Signed) {
  switch (Op) {
  case BO_Add:
    return Signed ? "add" : "wrapping_add";
  case BO_Sub:
    return Signed ? "sub" : "wrapping_sub";
  case BO_Mul:
    return Signed ? "mul" : "wrapping_mul";
  case BO_Div:
    return "div";
  case BO_Rem:
    return "rem";
  case BO_Shl:
    return "shl";
  case BO_Shr:
    return "shr";
  case BO_And:
    return "bit_and";
  case BO_Or:
    return "bit_or";
  case BO_Xor:
    return "bit_xor";
  default:
    return nullptr;
  }
}

class Arith {
public:
  explicit Arith(cxxr::Session &S) : S(S) {}

  std::optional<std::string> rewrite(const Stmt *N, cxxr::Rebuilder &RB) {
    if (std::optional<std::string> L = constantMacro(N)) {
      return L;
    }
    if (const auto *BO = dyn_cast<BinaryOperator>(N)) {
      return binary(BO, RB);
    }
    if (const auto *UO = dyn_cast<UnaryOperator>(N)) {
      return unary(UO, RB);
    }
    return std::nullopt;
  }

private:
  cxxr::Session &S;

  static bool containsArith(const Stmt *N) {
    if (const auto *BO = dyn_cast<BinaryOperator>(N);
        BO != nullptr && helper(BO->getOpcode(), true) != nullptr) {
      return true;
    }
    if (const auto *UO = dyn_cast<UnaryOperator>(N);
        UO != nullptr && (UO->getOpcode() == UO_Minus || UO->getOpcode() == UO_Not)) {
      return true;
    }
    return std::ranges::any_of(N->children(), [](const Stmt *C) { return C != nullptr && containsArith(C); });
  }

  // A whole macro expansion that is an integer constant expression with
  // arithmetic inside (INT_MIN is `(-INT_MAX - 1)`) becomes its value,
  // spelled as a literal of its type: the same value of the same type.
  std::optional<std::string> constantMacro(const Stmt *N) const {
    const auto *E = dyn_cast<Expr>(N);
    if (E == nullptr || !E->getBeginLoc().isMacroID() || !E->getEndLoc().isMacroID() ||
        S.SM.getExpansionLoc(E->getBeginLoc()) != S.SM.getExpansionLoc(E->getEndLoc()) ||
        E->isValueDependent() || !E->getType()->isIntegerType() || cxxr::literalValue(E, S.Ctx) ||
        !containsArith(E) || S.fileRange(E->getSourceRange()).isInvalid()) {
      return std::nullopt;
    }
    const std::optional<llvm::APSInt> V = E->getIntegerConstantExpr(S.Ctx);
    if (!V) {
      return std::nullopt;
    }
    return cxxr::spellLiteral(*V, E->getType(), S.Ctx);
  }

  // An operand converted to the type the operator computes in. AsArg: the
  // text becomes a function argument (outer parentheses can go). nullopt
  // when the type has no spelling; Rebuilder::unwritable() when the operand
  // is not writable (inside a macro). A chain of implicit conversions here
  // is a promotion (value-preserving) then a conversion, so converting
  // straight from the written operand's type gives the same value.
  std::optional<std::string> operand(const Expr *E, cxxr::Rebuilder &RB, bool AsArg) const {
    const Expr *Written = E->IgnoreImpCasts();
    const Expr *Core = E->IgnoreParenImpCasts();
    const QualType To = E->getType();
    if (S.Ctx.hasSameUnqualifiedType(To, Core->getType())) {
      const std::optional<std::string> T = AsArg ? RB.arg(Written) : RB.text(Written);
      return T ? *T : cxxr::Rebuilder::unwritable();
    }
    if (const std::optional<llvm::APSInt> V = cxxr::literalValue(Core, S.Ctx)) {
      if (std::optional<std::string> L = cxxr::spellLiteral(*V, To, S.Ctx)) {
        return L;
      }
    }
    const std::optional<std::string> T = cxxr::spellType(To.getUnqualifiedType(), S.Ctx);
    if (!T) {
      return std::nullopt;
    }
    const std::optional<std::string> Inner = RB.arg(Written);
    if (!Inner) {
      return cxxr::Rebuilder::unwritable();
    }
    return "static_cast<" + *T + ">(" + *Inner + ")";
  }

  // Whether the operand only needs a conversion C++ allows implicitly in
  // the subset: none at all, or a literal that the target type holds.
  bool convertsOnlyLiterals(const Expr *E) const {
    const Expr *Core = E->IgnoreParenImpCasts();
    if (S.Ctx.hasSameUnqualifiedType(E->getType(), Core->getType())) {
      return true;
    }
    const std::optional<llvm::APSInt> V = cxxr::literalValue(Core, S.Ctx);
    return V && cxxr::spellLiteral(*V, E->getType(), S.Ctx);
  }

  std::optional<std::string> binary(const BinaryOperator *BO, cxxr::Rebuilder &RB) {
    const QualType T = BO->getType();
    if (BO->isCompoundAssignmentOp()) {
      if (T->isIntegerType()) {
        RB.finding(BO->getOperatorLoc(),
                   "compound assignment kept: the incdec pass rewrites it as a statement");
      }
      return std::nullopt;
    }
    const BinaryOperatorKind Op = BO->getOpcode();
    if (BO->isComparisonOp()) {
      const QualType L = BO->getLHS()->getType();
      if (BO->isInstantiationDependent() || !L->isIntegerType() ||
          !BO->getRHS()->getType()->isIntegerType()) {
        return std::nullopt;
      }
      if (convertsOnlyLiterals(BO->getLHS()) && convertsOnlyLiterals(BO->getRHS())) {
        return std::nullopt;
      }
      const std::optional<std::string> A = operand(BO->getLHS(), RB, false);
      const std::optional<std::string> B = operand(BO->getRHS(), RB, false);
      if (!A || !B) {
        RB.finding(BO->getOperatorLoc(), "comparison kept: an operand type has no fixed-width name");
        return std::nullopt;
      }
      if (cxxr::Rebuilder::isUnwritable(A) || cxxr::Rebuilder::isUnwritable(B)) {
        return cxxr::Rebuilder::unwritable();
      }
      return *A + " " + BinaryOperator::getOpcodeStr(Op).str() + " " + *B;
    }
    const char *H = helper(Op, T->isSignedIntegerType());
    if (H == nullptr) {
      return std::nullopt;
    }
    if (BO->isInstantiationDependent()) {
      RB.finding(BO->getOperatorLoc(), "operator kept: its operand types depend on a template parameter");
      return std::nullopt;
    }
    // Pointer difference has an integer type but pointer operands: not
    // integer arithmetic.
    if (!T->isIntegerType() || !BO->getLHS()->getType()->isIntegerType() ||
        !BO->getRHS()->getType()->isIntegerType()) {
      return std::nullopt;
    }
    if (isLongLong(T)) {
      RB.finding(BO->getOperatorLoc(), "operator kept: long long has no fixed-width name in the subset");
      return std::nullopt;
    }
    const std::optional<std::string> A = operand(BO->getLHS(), RB, true);
    const std::optional<std::string> B = operand(BO->getRHS(), RB, true);
    if (!A || !B) {
      RB.finding(BO->getOperatorLoc(), "operator kept: an operand type has no fixed-width name");
      return std::nullopt;
    }
    if (cxxr::Rebuilder::isUnwritable(A) || cxxr::Rebuilder::isUnwritable(B)) {
      return cxxr::Rebuilder::unwritable();
    }
    return std::string("cb::") + H + "(" + *A + ", " + *B + ")";
  }

  std::optional<std::string> unary(const UnaryOperator *UO, cxxr::Rebuilder &RB) {
    const QualType T = UO->getType();
    const UnaryOperatorKind Op = UO->getOpcode();
    if (!T->isIntegerType()) {
      return std::nullopt;
    }
    if (UO->isIncrementDecrementOp()) {
      RB.finding(UO->getOperatorLoc(), "increment kept: the incdec pass rewrites it as a statement");
      return std::nullopt;
    }
    if (Op != UO_Minus && Op != UO_Not && Op != UO_Plus) {
      return std::nullopt;
    }
    if (UO->isInstantiationDependent()) {
      RB.finding(UO->getOperatorLoc(), "operator kept: its operand type depends on a template parameter");
      return std::nullopt;
    }
    if (Op == UO_Minus && cxxr::literalValue(UO, S.Ctx)) {
      // A negative literal is a literal.
      return std::nullopt;
    }
    if (isLongLong(T)) {
      RB.finding(UO->getOperatorLoc(), "operator kept: long long has no fixed-width name in the subset");
      return std::nullopt;
    }
    if (Op == UO_Plus) {
      // +a is a's promotion.
      return operand(UO->getSubExpr(), RB, false);
    }
    const std::optional<std::string> A = operand(UO->getSubExpr(), RB, true);
    if (!A) {
      RB.finding(UO->getOperatorLoc(), "operator kept: its operand type has no fixed-width name");
      return std::nullopt;
    }
    if (cxxr::Rebuilder::isUnwritable(A)) {
      return cxxr::Rebuilder::unwritable();
    }
    if (Op == UO_Not) {
      return "cb::bit_not(" + *A + ")";
    }
    return (T->isSignedIntegerType() ? "cb::neg(" : "cb::wrapping_neg(") + *A + ")";
  }
};

void run(cxxr::Session &S) {
  Arith A(S);
  cxxr::forEachTopLevelCode(S, [&](const Stmt *Code) {
    cxxr::Rebuilder RB(
        S, [&](const Stmt *N, cxxr::Rebuilder &R) { return A.rewrite(N, R); }, cxxr::isUnevaluatedOrConstant);
    if (RB.apply(Code)) {
      S.ensureRuntime();
    }
  });
}

const cxxr::RegisterPass Reg("arith", "integer operators -> cb:: helpers with C++'s semantics explicit", run);

} // namespace
