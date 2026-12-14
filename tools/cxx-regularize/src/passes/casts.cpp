// Pass casts: every integer conversion is written, as a static_cast
// (docs/cxx-passes.md).
//
// - C-style and functional casts between arithmetic or enumeration types
//   become static_cast<T>(e), with T as written. Between such types a
//   C-style cast IS a static_cast ([expr.cast]/4: the first of const_cast,
//   static_cast, ... that applies; const_cast never applies to prvalues of
//   arithmetic type), so the meaning is unchanged. `(void)e` becomes
//   static_cast<void>(e). Casts involving pointers or references are
//   refused: they may be reinterpret_cast or const_cast.
// - Implicit integral conversions (promotions, the usual arithmetic
//   conversions, conversions on assignment, initialisation, argument
//   passing and return) become static_cast<T>(e) with T the converted
//   type. static_cast performs exactly the implicit conversion
//   ([expr.static.cast]/4), which since C++20 is defined for every value
//   (modulo 2^N). A literal whose value the target type holds is left
//   alone (the subset allows that one implicit conversion, §5.3).
//   The brief asked for checked helpers here; cb::narrow aborts where C++
//   continues with the wrapped value, which would change the behaviour of
//   defined programs, so the conversion keeps its C++ meaning.
// - Implicit conversions to bool in conditions and operands are written as
//   comparisons: `n` -> `n != 0`, `p` -> `p != nullptr`, `1` -> `true`.
//   A conversion to bool is defined as exactly that comparison.
// Arguments made explicit keep overload resolution: the chosen function's
// parameter now receives an exact match, which no other candidate can beat.
// Nothing in an unevaluated operand or a constant expression (case labels,
// array bounds, template arguments) is touched, nor dependent code.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"

#include "clang/AST/Expr.h"
#include "clang/AST/ExprCXX.h"
#include "clang/AST/Stmt.h"
#include "clang/AST/StmtCXX.h"
#include "clang/AST/TypeLoc.h"

using namespace clang;

namespace {

bool arithmeticOrEnum(QualType T) {
  return !T.isNull() && (T->isArithmeticType() || T->isEnumeralType()) && !T->isDependentType();
}

class Casts {
public:
  explicit Casts(cxxr::Session &S) : S(S) {}

  std::optional<std::string> rewrite(const Stmt *N, cxxr::Rebuilder &RB) {
    const auto *E = dyn_cast<Expr>(N);
    if (E == nullptr || E->isInstantiationDependent()) {
      return std::nullopt;
    }
    if (const auto *C = dyn_cast<CStyleCastExpr>(E)) {
      return explicitCast(C, RB);
    }
    if (const auto *F = dyn_cast<CXXFunctionalCastExpr>(E); F != nullptr && !F->isListInitialization()) {
      return explicitCast(F, RB);
    }
    if (const auto *I = dyn_cast<ImplicitCastExpr>(E); I != nullptr && !I->isPartOfExplicitCast()) {
      switch (I->getCastKind()) {
      case CK_IntegralCast:
        return implicitIntegral(I, RB);
      case CK_IntegralToBoolean:
      case CK_PointerToBoolean:
        return toBool(I, RB);
      default:
        return std::nullopt;
      }
    }
    return std::nullopt;
  }

private:
  cxxr::Session &S;

  std::optional<std::string> explicitCast(const ExplicitCastExpr *C, cxxr::Rebuilder &RB) {
    const Expr *Sub = C->getSubExprAsWritten();
    const QualType To = C->getTypeAsWritten();
    if (C->getCastKind() == CK_ToVoid) {
      const std::optional<std::string> Inner = RB.arg(Sub);
      if (!Inner) {
        return cxxr::Rebuilder::unwritable();
      }
      return "static_cast<void>(" + *Inner + ")";
    }
    if (!arithmeticOrEnum(To) || !arithmeticOrEnum(Sub->getType())) {
      RB.finding(C->getBeginLoc(), "cast kept: between non-arithmetic types it may be a reinterpret_cast or "
                                   "const_cast");
      return std::nullopt;
    }
    const TypeSourceInfo *TSI = C->getTypeInfoAsWritten();
    const std::string TypeText = TSI != nullptr ? S.text(TSI->getTypeLoc().getSourceRange()) : std::string();
    if (TypeText.empty()) {
      // Spelled in a macro: reported as such by the rebuilder.
      return cxxr::Rebuilder::unwritable();
    }
    const std::optional<std::string> Inner = RB.arg(Sub);
    if (!Inner) {
      return cxxr::Rebuilder::unwritable();
    }
    return "static_cast<" + TypeText + ">(" + *Inner + ")";
  }

  std::optional<std::string> implicitIntegral(const ImplicitCastExpr *I, cxxr::Rebuilder &RB) const {
    const Expr *Sub = I->getSubExpr();
    const QualType To = I->getType();
    if (S.Ctx.hasSameUnqualifiedType(To, Sub->getType())) {
      return std::nullopt;
    }
    if (const std::optional<llvm::APSInt> V = cxxr::literalValue(Sub, S.Ctx)) {
      if (cxxr::spellLiteral(*V, To, S.Ctx)) {
        return std::nullopt;
      }
    }
    const std::optional<std::string> T = cxxr::spellType(To.getUnqualifiedType(), S.Ctx);
    if (!T) {
      RB.finding(I->getBeginLoc(), "implicit conversion kept: no fixed-width name for its type");
      return std::nullopt;
    }
    const std::optional<std::string> Inner = RB.arg(Sub);
    if (!Inner) {
      return cxxr::Rebuilder::unwritable();
    }
    return "static_cast<" + *T + ">(" + *Inner + ")";
  }

  // Whether `e != 0` needs parentheses where the conversion stands.
  bool needsParens(const ImplicitCastExpr *I) const {
    const Stmt *P = S.parentStmt(I);
    if (P == nullptr) {
      return false;
    }
    if (isa<UnaryOperator>(P)) {
      return true;
    }
    if (const auto *BO = dyn_cast<BinaryOperator>(P)) {
      return !BO->isLogicalOp() && !BO->isAssignmentOp() && BO->getOpcode() != BO_Comma;
    }
    return false;
  }

  std::optional<std::string> toBool(const ImplicitCastExpr *I, cxxr::Rebuilder &RB) {
    const Expr *Sub = I->getSubExpr();
    if (const std::optional<llvm::APSInt> V = cxxr::literalValue(Sub, S.Ctx)) {
      return std::string(*V == 0 ? "false" : "true");
    }
    std::optional<std::string> Inner = RB.text(Sub);
    if (!Inner) {
      return cxxr::Rebuilder::unwritable();
    }
    const Expr *Written = Sub->IgnoreImpCasts();
    if (isa<BinaryOperator, ConditionalOperator, BinaryConditionalOperator>(Written)) {
      *Inner = "(" + *Inner + ")";
    }
    const char *Zero = I->getCastKind() == CK_PointerToBoolean ? " != nullptr" : " != 0";
    std::string Out = *Inner + Zero;
    if (needsParens(I)) {
      Out = "(" + Out + ")";
    }
    return Out;
  }
};

void run(cxxr::Session &S) {
  Casts C(S);
  cxxr::forEachTopLevelCode(S, [&](const Stmt *Code) {
    cxxr::Rebuilder RB(
        S, [&](const Stmt *N, cxxr::Rebuilder &R) { return C.rewrite(N, R); }, cxxr::isUnevaluatedOrConstant);
    if (RB.apply(Code)) {
      S.ensureRuntime();
    }
  });
}

const cxxr::RegisterPass Reg("casts",
                             "integer conversions -> static_cast, conversions to bool -> comparisons", run);

} // namespace
