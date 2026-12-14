// Pass int-types: the platform integer types are spelled by their
// fixed-width names (docs/cxx-passes.md).
//
// int -> std::int32_t, unsigned -> std::uint32_t, long -> std::int64_t,
// unsigned long -> std::uint64_t, short / unsigned short -> std::int16_t /
// std::uint16_t, signed char / unsigned char -> std::int8_t / std::uint8_t.
// On LP64 with glibc each fixed-width name is a typedef of exactly that
// type, so the program after the pass is the same program to the compiler.
// `long long` is refused: std::int64_t is `long`, a different type.
// A plain `char` local used only as a number becomes std::int8_t: char and
// signed char have the same values and promotions on x86-64, and a variable
// whose every read is converted to another integer type never shows which
// of the two it was.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"

#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/AST/TypeLoc.h"
#include "clang/Lex/Lexer.h"

#include <set>

using namespace clang;

namespace {

class IntTypesVisitor : public RecursiveASTVisitor<IntTypesVisitor> {
public:
  explicit IntTypesVisitor(cxxr::Session &S) : S(S) {}

  bool VisitFunctionDecl(FunctionDecl *FD) {
    // `int main` stays: the one place the subset writes `int`.
    if (FD->isMain()) {
      MainReturn.insert(FD->getReturnTypeSourceRange().getBegin());
    }
    return true;
  }

  bool VisitVarDecl(VarDecl *VD) {
    if (VD->getType().getCanonicalType().getUnqualifiedType() != S.Ctx.CharTy ||
        !S.inMainFile(VD->getLocation())) {
      return true;
    }
    if (VD->isLocalVarDecl() && !isa<ParmVarDecl>(VD) && usedOnlyAsNumber(VD)) {
      NumericChars.insert(VD);
    } else {
      S.finding(VD->getLocation(),
                "char kept: '" + VD->getNameAsString() + "' is used as a character, not only as a number");
    }
    return true;
  }

  bool VisitBuiltinTypeLoc(BuiltinTypeLoc TL) {
    const SourceRange R = TL.getSourceRange();
    if (R.isInvalid() || !S.SM.isInMainFile(S.SM.getExpansionLoc(R.getBegin()))) {
      return true;
    }
    if (MainReturn.contains(R.getBegin())) {
      return true;
    }
    const BuiltinType::Kind K = TL.getTypePtr()->getKind();
    std::string Name;
    switch (K) {
    case BuiltinType::Int:
      Name = "std::int32_t";
      break;
    case BuiltinType::UInt:
      Name = "std::uint32_t";
      break;
    case BuiltinType::Long:
      Name = "std::int64_t";
      break;
    case BuiltinType::ULong:
      Name = "std::uint64_t";
      break;
    case BuiltinType::Short:
      Name = "std::int16_t";
      break;
    case BuiltinType::UShort:
      Name = "std::uint16_t";
      break;
    case BuiltinType::SChar:
      Name = "std::int8_t";
      break;
    case BuiltinType::UChar:
      Name = "std::uint8_t";
      break;
    case BuiltinType::Char_S:
      CharLocs.push_back(TL);
      return true;
    case BuiltinType::LongLong:
    case BuiltinType::ULongLong:
      S.finding(R.getBegin(), "long long kept: std::int64_t is long, a different type of the same width");
      return true;
    default:
      return true;
    }
    if (R.getBegin().isMacroID() || R.getEnd().isMacroID()) {
      S.finding(R.getBegin(), "integer type spelled in a macro expansion kept");
      return true;
    }
    if (!keywordsOnly(R)) {
      S.finding(R.getBegin(), "integer type with cv-qualifiers between its keywords kept");
      return true;
    }
    if (S.replace(R, Name)) {
      S.ensureRuntime();
    }
    return true;
  }

  // Plain chars are rewritten after the traversal, when every local of type
  // char is known.
  void finish() {
    for (const BuiltinTypeLoc &TL : CharLocs) {
      const VarDecl *Owner = nullptr;
      for (const VarDecl *VD : NumericChars) {
        const TypeSourceInfo *TSI = VD->getTypeSourceInfo();
        if (TSI != nullptr && TSI->getTypeLoc().getUnqualifiedLoc().getBeginLoc() == TL.getBeginLoc()) {
          Owner = VD;
        }
      }
      if (Owner == nullptr) {
        continue;
      }
      const SourceRange R = TL.getSourceRange();
      if (R.getBegin().isFileID() && R.getEnd().isFileID() && keywordsOnly(R) &&
          S.replace(R, "std::int8_t")) {
        S.ensureRuntime();
      }
    }
  }

private:
  cxxr::Session &S;
  std::set<SourceLocation> MainReturn;
  std::set<const VarDecl *> NumericChars;
  std::vector<BuiltinTypeLoc> CharLocs;

  // The range holds only the keywords of an integer type (no `const` in
  // the middle, as in `unsigned const int`).
  [[nodiscard]] bool keywordsOnly(SourceRange R) const {
    static const std::set<std::string> Keywords = {"signed", "unsigned", "short", "long", "int", "char"};
    const unsigned End = S.SM.getFileOffset(R.getEnd());
    SourceLocation Loc = R.getBegin();
    while (true) {
      Token Tok;
      if (Lexer::getRawToken(Loc, Tok, S.SM, S.LO, /*IgnoreWhiteSpace=*/true)) {
        return false;
      }
      if (!Tok.is(tok::raw_identifier) || !Keywords.contains(Tok.getRawIdentifier().str())) {
        return false;
      }
      if (S.SM.getFileOffset(Tok.getLocation()) >= End) {
        return true;
      }
      Loc = Tok.getEndLoc();
    }
  }

  // Every use of the char variable is a read converted to another integer
  // type, the target of an assignment or the operand of ++ / --.
  [[nodiscard]] bool usedOnlyAsNumber(const VarDecl *VD) const {
    const DeclContext *DC = VD->getParentFunctionOrMethod();
    const auto *FD = dyn_cast_or_null<FunctionDecl>(DC);
    if (FD == nullptr || FD->getBody() == nullptr) {
      return false;
    }
    // The initializer, if any, converts to char; it converts to signed char
    // the same way (modulo 2^8, both signed on x86-64).
    for (const DeclRefExpr *Ref : cxxr::refsTo(FD->getBody(), VD)) {
      if (Ref->refersToEnclosingVariableOrCapture()) {
        return false;
      }
      const Stmt *Child = Ref;
      const Stmt *P = S.parentStmt(Ref);
      while (P != nullptr && isa<ParenExpr>(P)) {
        Child = P;
        P = S.parentStmt(P);
      }
      if (P == nullptr) {
        return false;
      }
      if (const auto *ICE = dyn_cast<ImplicitCastExpr>(P);
          ICE != nullptr && ICE->getCastKind() == CK_LValueToRValue) {
        const Stmt *Q = S.parentStmt(ICE);
        const auto *Conv = dyn_cast_or_null<ImplicitCastExpr>(Q);
        if (Conv == nullptr ||
            (Conv->getCastKind() != CK_IntegralCast && Conv->getCastKind() != CK_IntegralToBoolean)) {
          return false;
        }
        continue;
      }
      if (const auto *BO = dyn_cast<BinaryOperator>(P);
          BO != nullptr && BO->isAssignmentOp() && BO->getLHS() == Child) {
        // The value of the assignment expression is the char itself.
        const Stmt *Q = S.parentStmt(BO);
        if (Q == nullptr || isa<Expr>(Q)) {
          return false;
        }
        continue;
      }
      if (const auto *UO = dyn_cast<UnaryOperator>(P); UO != nullptr && UO->isIncrementDecrementOp()) {
        const Stmt *Q = S.parentStmt(UO);
        if (Q == nullptr || isa<Expr>(Q)) {
          return false;
        }
        continue;
      }
      return false;
    }
    return true;
  }
};

void run(cxxr::Session &S) {
  IntTypesVisitor V(S);
  V.TraverseDecl(S.Ctx.getTranslationUnitDecl());
  V.finish();
}

const cxxr::RegisterPass Reg("int-types", "platform integer types -> fixed-width names", run);

} // namespace
