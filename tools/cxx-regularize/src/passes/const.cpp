// Pass const: what a program never modifies is declared const
// (docs/cxx-passes.md, docs/bijection.md section 4.2).
//
//   int n = v.size();                 ->  const int n = v.size();
//   long total(std::vector<long>& v)  ->  long total(const std::vector<long>& v)
//
// (a) A local variable with an initializer, of integer, bool or enumeration
// type, std::string, std::vector, std::array or an aggregate of the main
// file, whose every use is a read, becomes const.
// (b) A `T&` parameter of a function defined in the main file whose every
// use in the body is a read becomes `const T&`, in every declaration.
//
// Proof. Adding const changes no value: the object is the same object and
// every use reads it. It could change the program only through the type
// of an expression naming the object, so each use must be one whose
// meaning provably does not depend on that const:
// - an lvalue-to-rvalue conversion (a read of the value), sizeof, a
//   discarded expression;
// - a field access whose result is again such a use, a C array element of
//   a field likewise, a scalar ?: operand likewise;
// - binding to a `const T&` parameter of a function called directly: the
//   overload set viable for a const argument is a subset of the one for a
//   non-const argument, and a candidate that binds a const reference ranks
//   the same against every other for both, so the call resolves to the
//   same function;
// - the source of a copy by a constructor taking `const T&`, of a class
//   with no constructor taking `T&` and no constructor template (std
//   containers and aggregates), so the same constructor is chosen;
// - a call of a const member function that has no non-const overload (the
//   same function is called), or of operator[] / at / front / back of
//   std::vector, std::array or std::string whose result is again such a
//   use: the standard gives the const and non-const overloads the same
//   effect, returning the same element by const or non-const reference;
// - the range of a range-for over std::vector, std::array or std::string
//   whose loop variable is a copy (by such a constructor) or a const
//   reference: the const iterators visit the same elements.
// Anything else (assignment, ++, a non-const reference, the address, a
// lambda capture, decltype, a return by name, which may move) keeps the
// variable as it is. Parameters change the function's type, so (b) also
// requires: no other function of the same name in the translation unit
// (no overload or ADL candidate can change rank), every declaration in the
// main file, not virtual, not a template, not a constructor or lambda,
// never named except as a callee (the address would have the old type),
// and the whole program visible unless the function has internal linkage.
// The parameters and locals are decided together, to a fixpoint, so one
// run reaches what repeated runs would.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"

#include "clang/AST/DeclCXX.h"
#include "clang/AST/DeclTemplate.h"
#include "clang/AST/ExprCXX.h"
#include "clang/AST/ParentMapContext.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/AST/StmtCXX.h"
#include "clang/AST/TypeLoc.h"

#include <algorithm>
#include <cstdint>
#include <map>
#include <set>
#include <utility>
#include <vector>

using namespace clang;

namespace {

enum class Kind : std::uint8_t { Read, Mutates, Unknown };

struct Verdict {
  Kind K = Kind::Read;
  std::string Why;
};

Verdict read() { return {}; }
Verdict mutates(std::string Why) { return {.K = Kind::Mutates, .Why = std::move(Why)}; }
Verdict unknown(std::string Why) { return {.K = Kind::Unknown, .Why = std::move(Why)}; }

bool isStdRecord(QualType T, std::initializer_list<llvm::StringRef> Names) {
  const auto *RD = T.getCanonicalType()->getAsCXXRecordDecl();
  if (RD == nullptr || !RD->isInStdNamespace()) {
    return false;
  }
  return std::ranges::any_of(Names, [&](llvm::StringRef N) { return RD->getName() == N; });
}

bool isStdContainer(QualType T) { return isStdRecord(T, {"vector", "array", "basic_string"}); }

// Copying from a const or a non-const lvalue of this class picks the same
// constructor.
bool copySafe(const CXXRecordDecl *RD) {
  if (RD == nullptr) {
    return true;
  }
  if (isStdContainer(QualType(RD->getTypeForDecl(), 0))) {
    return true;
  }
  if (!RD->hasDefinition()) {
    return false;
  }
  for (const Decl *D : RD->decls()) {
    if (const auto *FT = dyn_cast<FunctionTemplateDecl>(D);
        FT != nullptr && isa<CXXConstructorDecl>(FT->getTemplatedDecl())) {
      return false;
    }
  }
  for (const CXXConstructorDecl *C : RD->ctors()) {
    unsigned Quals = 0;
    if (C->isCopyConstructor(Quals) && (Quals & Qualifiers::Const) == 0) {
      return false;
    }
  }
  return RD->hasUserDeclaredCopyConstructor() || RD->implicitCopyConstructorHasConstParam();
}

// Facts about the whole translation unit: function names and references,
// variables named in decltype, range-for statements.
class Scanner : public RecursiveASTVisitor<Scanner> {
public:
  explicit Scanner(const cxxr::Session &S) : S(S) {}
  [[nodiscard]] bool shouldVisitTemplateInstantiations() const { return true; }

  std::map<std::string, std::set<const FunctionDecl *>> Names;
  std::map<const FunctionDecl *, std::string> Named; // why a function's type may not change
  std::set<const ValueDecl *> InDecltype;
  std::map<const Expr *, const CXXForRangeStmt *> Ranges;

  bool VisitFunctionDecl(FunctionDecl *FD) {
    Names[FD->getDeclName().getAsString()].insert(FD->getCanonicalDecl());
    return true;
  }

  bool VisitDeclRefExpr(DeclRefExpr *E) {
    if (const auto *FD = dyn_cast<FunctionDecl>(E->getDecl()); FD != nullptr && !isCallee(E)) {
      Named.emplace(FD->getCanonicalDecl(), "its address is taken");
    }
    return true;
  }

  bool VisitMemberExpr(MemberExpr *E) {
    if (const auto *MD = dyn_cast<CXXMethodDecl>(E->getMemberDecl()); MD != nullptr && !isCallee(E)) {
      Named.emplace(MD->getCanonicalDecl(), "it is named other than in a call");
    }
    return true;
  }

  bool VisitOverloadExpr(OverloadExpr *E) {
    for (const NamedDecl *D : E->decls()) {
      const NamedDecl *U = D->getUnderlyingDecl();
      if (const auto *FT = dyn_cast<FunctionTemplateDecl>(U)) {
        U = FT->getTemplatedDecl();
      }
      if (const auto *FD = dyn_cast<FunctionDecl>(U)) {
        Named.emplace(FD->getCanonicalDecl(), "it is named in a template");
      }
    }
    return true;
  }

  bool VisitUsingShadowDecl(UsingShadowDecl *D) {
    if (const auto *FD = dyn_cast<FunctionDecl>(D->getTargetDecl())) {
      Named.emplace(FD->getCanonicalDecl(), "it is named by a using-declaration");
    }
    return true;
  }

  bool VisitDecltypeTypeLoc(DecltypeTypeLoc TL) {
    collect(TL.getUnderlyingExpr());
    return true;
  }

  bool VisitTypeOfExprTypeLoc(TypeOfExprTypeLoc TL) {
    collect(TL.getUnderlyingExpr());
    return true;
  }

  bool VisitCXXForRangeStmt(CXXForRangeStmt *FR) {
    if (const Expr *R = FR->getRangeInit()) {
      Ranges[R] = FR;
    }
    return true;
  }

private:
  const cxxr::Session &S;

  void collect(const Stmt *St) {
    if (St == nullptr) {
      return;
    }
    if (const auto *DRE = dyn_cast<DeclRefExpr>(St)) {
      InDecltype.insert(DRE->getDecl());
    }
    for (const Stmt *C : St->children()) {
      collect(C);
    }
  }

  [[nodiscard]] bool isCallee(const Expr *E) const {
    const Stmt *Cur = E;
    const Stmt *P = S.parentStmt(Cur);
    while (P != nullptr && (isa<ParenExpr>(P) || isa<ImplicitCastExpr>(P))) {
      Cur = P;
      P = S.parentStmt(P);
    }
    if (const auto *CE = dyn_cast_or_null<CallExpr>(P)) {
      return CE->getCallee() == Cur;
    }
    return false;
  }
};

// The candidates, collected without template instantiations.
class Collector : public RecursiveASTVisitor<Collector> {
public:
  explicit Collector(const cxxr::Session &S) : S(S) {}

  std::vector<const VarDecl *> Locals;
  std::vector<const FunctionDecl *> Functions;

  bool VisitVarDecl(VarDecl *VD) {
    if (S.inMainFile(VD) && VD->isLocalVarDecl() && VD->hasLocalStorage() && !isa<ParmVarDecl>(VD) &&
        !isa<DecompositionDecl>(VD) && !VD->isInitCapture() && !VD->isCXXForRangeDecl() &&
        !VD->isExceptionVariable() && VD->hasInit() && !VD->getDeclContext()->isDependentContext()) {
      Locals.push_back(VD);
    }
    return true;
  }

  bool VisitFunctionDecl(FunctionDecl *FD) {
    if (S.inMainFile(FD) && FD->doesThisDeclarationHaveABody()) {
      for (const ParmVarDecl *P : FD->parameters()) {
        const auto *RT = P->getType()->getAs<LValueReferenceType>();
        if (RT != nullptr && !RT->getPointeeType().isConstQualified() &&
            !RT->getPointeeType()->isFunctionType()) {
          Functions.push_back(FD);
          break;
        }
      }
    }
    return true;
  }

private:
  const cxxr::Session &S;
};

class ConstPass {
public:
  explicit ConstPass(cxxr::Session &S) : S(S), Facts(S), Cands(S) {}

  void run() {
    Facts.TraverseDecl(S.Ctx.getTranslationUnitDecl());
    Cands.TraverseDecl(S.Ctx.getTranslationUnitDecl());
    struct Param {
      const FunctionDecl *FD;
      unsigned Index;
      std::string Refused;
    };
    std::vector<Param> Params;
    for (const FunctionDecl *FD : Cands.Functions) {
      const std::string Refused = functionRefused(FD);
      for (unsigned I = 0; I < FD->getNumParams(); ++I) {
        const auto *RT = FD->getParamDecl(I)->getType()->getAs<LValueReferenceType>();
        if (RT != nullptr && !RT->getPointeeType().isConstQualified() &&
            !RT->getPointeeType()->isFunctionType()) {
          Params.push_back(
              Param{.FD = FD, .Index = I, .Refused = Refused.empty() ? paramRefused(FD, I) : Refused});
        }
      }
    }
    // The parameters that become const, to a fixpoint: a call passing one
    // parameter on to another that becomes const reads it.
    bool Changed = true;
    while (Changed) {
      Changed = false;
      for (const Param &P : Params) {
        const std::pair<const FunctionDecl *, unsigned> Key(P.FD->getCanonicalDecl(), P.Index);
        if (!P.Refused.empty() || ConstParams.contains(Key)) {
          continue;
        }
        if (uses(P.FD->getParamDecl(P.Index), P.FD->getBody()).K == Kind::Read) {
          ConstParams.insert(Key);
          Changed = true;
        }
      }
    }
    for (const Param &P : Params) {
      const ParmVarDecl *PD = P.FD->getParamDecl(P.Index);
      const std::string What =
          "parameter '" + PD->getNameAsString() + "' of '" + P.FD->getNameAsString() + "'";
      if (ConstParams.contains({P.FD->getCanonicalDecl(), P.Index})) {
        rewriteParam(P.FD, P.Index);
        continue;
      }
      const Verdict V = uses(PD, P.FD->getBody());
      if (V.K != Kind::Mutates && !P.Refused.empty()) {
        S.finding(PD->getLocation(), What + " not made const&: " + P.Refused);
      } else if (V.K == Kind::Unknown) {
        S.finding(PD->getLocation(), What + " not made const&: " + V.Why);
      }
    }
    locals();
  }

private:
  cxxr::Session &S;
  Scanner Facts;
  Collector Cands;
  std::set<std::pair<const FunctionDecl *, unsigned>> ConstParams;

  // ---- which functions may change type --------------------------------------

  std::string functionRefused(const FunctionDecl *FD) const {
    if (FD->isTemplated() || FD->isTemplateInstantiation() || FD->isFunctionTemplateSpecialization()) {
      return "the function is a template";
    }
    if (const auto *MD = dyn_cast<CXXMethodDecl>(FD)) {
      if (MD->isVirtual()) {
        return "the function is virtual";
      }
      if (MD->getParent()->isLambda()) {
        return "the function is a lambda";
      }
      if (isa<CXXConstructorDecl>(MD) || isa<CXXDestructorDecl>(MD) || isa<CXXConversionDecl>(MD)) {
        return "the function is a constructor";
      }
    }
    if (FD->isMain()) {
      return "the function is main";
    }
    for (const FunctionDecl *R : FD->redecls()) {
      if (!S.inMainFile(R) || !R->getLocation().isFileID()) {
        return "a declaration of the function is outside the main file or in a macro";
      }
    }
    if (const auto It = Facts.Names.find(FD->getDeclName().getAsString());
        It != Facts.Names.end() && It->second.size() > 1) {
      return "another function has the same name, and overload resolution could change";
    }
    if (const auto It = Facts.Named.find(FD->getCanonicalDecl()); It != Facts.Named.end()) {
      return It->second;
    }
    if (!S.Opts.WholeProgram && FD->isExternallyVisible()) {
      return "the function has external linkage and the program is not whole";
    }
    return "";
  }

  std::string paramRefused(const FunctionDecl *FD, unsigned I) const {
    for (const FunctionDecl *R : FD->redecls()) {
      const ParmVarDecl *P = R->getParamDecl(I);
      const TypeSourceInfo *TSI = P->getTypeSourceInfo();
      const auto RL =
          TSI == nullptr ? LValueReferenceTypeLoc() : TSI->getTypeLoc().getAs<LValueReferenceTypeLoc>();
      if (RL.isNull()) {
        return "its type is not written as T&";
      }
      const TypeLoc PL = RL.getPointeeLoc().getUnqualifiedLoc();
      if (PL.getAs<PointerTypeLoc>() || PL.getAs<MemberPointerTypeLoc>() || PL.getAs<ArrayTypeLoc>() ||
          PL.getAs<ParenTypeLoc>() || PL.getAs<FunctionTypeLoc>()) {
        return "a const written before its type would not qualify the referenced type";
      }
      if (!S.inMainFile(RL.getPointeeLoc().getBeginLoc())) {
        return "its type is written inside a macro expansion";
      }
    }
    if (FD->getParamDecl(I)->getType()->isDependentType()) {
      return "its type depends on a template parameter";
    }
    return "";
  }

  void rewriteParam(const FunctionDecl *FD, unsigned I) {
    for (const FunctionDecl *R : FD->redecls()) {
      const auto RL = R->getParamDecl(I)->getTypeSourceInfo()->getTypeLoc().getAs<LValueReferenceTypeLoc>();
      S.insertBefore(RL.getPointeeLoc().getBeginLoc(), "const ");
    }
  }

  // ---- uses -----------------------------------------------------------------

  // Every use of V in Body.
  Verdict uses(const VarDecl *V, const Stmt *Body) const {
    if (Facts.InDecltype.contains(V)) {
      return unknown("it is named in decltype");
    }
    Verdict Out = read();
    for (const DeclRefExpr *Ref : cxxr::refsTo(Body, V)) {
      Verdict U =
          Ref->refersToEnclosingVariableOrCapture() ? unknown("it is captured by a lambda") : use(Ref);
      if (U.K == Kind::Mutates) {
        return U;
      }
      if (U.K == Kind::Unknown && Out.K == Kind::Read) {
        Out = std::move(U);
      }
    }
    return Out;
  }

  // The use of the object (or a part of it) that the lvalue E denotes.
  Verdict use(const Expr *E) const {
    const auto Parents = S.Ctx.getParents(*E);
    if (Parents.empty()) {
      return unknown("it is used where the pass cannot see");
    }
    const Stmt *P = Parents[0].get<Stmt>();
    if (P == nullptr) {
      if (const auto It = Facts.Ranges.find(E); It != Facts.Ranges.end()) {
        return rangeFor(E, It->second);
      }
      if (const auto *VD = Parents[0].get<VarDecl>(); VD != nullptr && VD->getType()->isReferenceType()) {
        return VD->getType()->getPointeeType().isConstQualified()
                   ? unknown("a const reference variable binds it")
                   : mutates("a reference variable binds it");
      }
      return unknown("it initializes something the pass does not follow");
    }
    if (isa<ParenExpr>(P) || isa<ExprWithCleanups>(P)) {
      return use(cast<Expr>(P));
    }
    if (isa<CompoundStmt>(P)) {
      return read();
    }
    if (const auto *ICE = dyn_cast<ImplicitCastExpr>(P)) {
      switch (ICE->getCastKind()) {
      case CK_LValueToRValue:
        return read();
      case CK_NoOp:
      case CK_DerivedToBase:
      case CK_UncheckedDerivedToBase:
        return use(ICE);
      case CK_ArrayToPointerDecay: {
        const auto *ASE = dyn_cast_or_null<ArraySubscriptExpr>(S.parentStmt(ICE));
        if (ASE != nullptr && ASE->getBase() == ICE) {
          return use(ASE);
        }
        return unknown("it decays to a pointer");
      }
      default:
        return unknown("it is converted");
      }
    }
    if (isa<UnaryExprOrTypeTraitExpr>(P)) {
      return read();
    }
    if (const auto *ME = dyn_cast<MemberExpr>(P); ME != nullptr && ME->getBase() == E && !ME->isArrow()) {
      if (isa<FieldDecl>(ME->getMemberDecl())) {
        return use(ME);
      }
      if (const auto *MD = dyn_cast<CXXMethodDecl>(ME->getMemberDecl())) {
        const auto *Call = dyn_cast_or_null<CXXMemberCallExpr>(S.parentStmt(ME));
        if (Call == nullptr || Call->getCallee() != ME) {
          return unknown("a member function is named without a call");
        }
        return method(MD, E->getType(), Call);
      }
      return unknown("a member is used");
    }
    if (const auto *BO = dyn_cast<BinaryOperator>(P)) {
      if (BO->isAssignmentOp() && BO->getLHS() == E) {
        return mutates("it is assigned");
      }
      return unknown("it is an operand");
    }
    if (const auto *UO = dyn_cast<UnaryOperator>(P)) {
      if (UO->isIncrementDecrementOp()) {
        return mutates("it is incremented");
      }
      if (UO->getOpcode() == UO_AddrOf) {
        return mutates("its address is taken");
      }
      return unknown("it is an operand");
    }
    if (const auto *CO = dyn_cast<ConditionalOperator>(P)) {
      if ((CO->getTrueExpr() == E || CO->getFalseExpr() == E) && E->getType()->isScalarType()) {
        return use(CO);
      }
      return unknown("it is an operand of ?:");
    }
    if (const auto *Op = dyn_cast<CXXOperatorCallExpr>(P)) {
      const auto *MD = dyn_cast_or_null<CXXMethodDecl>(Op->getDirectCallee());
      if (MD != nullptr && Op->getNumArgs() > 0 && Op->getArg(0) == E) {
        return method(MD, E->getType(), Op);
      }
      for (unsigned I = 0; I < Op->getNumArgs(); ++I) {
        if (Op->getArg(I) == E) {
          return argument(Op->getDirectCallee(), MD != nullptr ? I - 1 : I);
        }
      }
      return unknown("it is used by an operator");
    }
    if (const auto *CE = dyn_cast<CallExpr>(P)) {
      for (unsigned I = 0; I < CE->getNumArgs(); ++I) {
        if (CE->getArg(I) == E) {
          return argument(CE->getDirectCallee(), I);
        }
      }
      return unknown("it is called");
    }
    if (const auto *CC = dyn_cast<CXXConstructExpr>(P)) {
      for (unsigned I = 0; I < CC->getNumArgs(); ++I) {
        if (CC->getArg(I) != E) {
          continue;
        }
        const CXXConstructorDecl *C = CC->getConstructor();
        if (I >= C->getNumParams()) {
          return unknown("it is passed to a variadic constructor");
        }
        const QualType PT = C->getParamDecl(I)->getType();
        if (!PT->isLValueReferenceType()) {
          return unknown("it is moved or passed to a constructor by value");
        }
        if (!PT->getPointeeType().isConstQualified()) {
          return mutates("a constructor takes it by reference");
        }
        return copySafe(C->getParent())
                   ? read()
                   : unknown("its class has constructors overload resolution could pick");
      }
      return unknown("it is used by a constructor");
    }
    if (isa<ReturnStmt>(P)) {
      return unknown("it is returned by name, which may move or bind a reference");
    }
    if (isa<LambdaExpr>(P)) {
      return unknown("it is captured by a lambda");
    }
    return unknown("it is used in a way the pass does not prove read-only");
  }

  Verdict argument(const FunctionDecl *Callee, unsigned I) const {
    if (Callee == nullptr) {
      return unknown("it is passed to an indirect call");
    }
    if (I >= Callee->getNumParams()) {
      return unknown("it is passed as a variadic argument");
    }
    const QualType PT = Callee->getParamDecl(I)->getType();
    if (const auto *RT = PT->getAs<LValueReferenceType>()) {
      if (RT->getPointeeType().isConstQualified() || ConstParams.contains({Callee->getCanonicalDecl(), I})) {
        return read();
      }
      return mutates("it is passed by non-const reference");
    }
    return unknown("it is passed by rvalue reference or by value without a copy");
  }

  // A call of member function MD on the object.
  Verdict method(const CXXMethodDecl *MD, QualType Object, const Expr *Call) const {
    if (MD->isStatic()) {
      return read();
    }
    static const std::set<std::string> Accessors = {"operator[]", "at", "front", "back"};
    if (!MD->isConst()) {
      if (isStdContainer(Object) && Accessors.contains(MD->getDeclName().getAsString())) {
        return use(Call);
      }
      return mutates("a non-const member function is called");
    }
    std::vector<const CXXRecordDecl *> Classes = {MD->getParent()};
    if (const auto *RD = Object->getAsCXXRecordDecl()) {
      Classes.push_back(RD);
    }
    for (const CXXRecordDecl *RD : Classes) {
      for (const NamedDecl *D : RD->lookup(MD->getDeclName())) {
        const NamedDecl *U = D->getUnderlyingDecl();
        if (const auto *FT = dyn_cast<FunctionTemplateDecl>(U)) {
          U = FT->getTemplatedDecl();
        }
        const auto *Other = dyn_cast<CXXMethodDecl>(U);
        if (Other == nullptr || (!Other->isConst() && !Other->isStatic())) {
          return unknown("'" + MD->getNameAsString() + "' has a non-const overload");
        }
      }
    }
    return read();
  }

  Verdict rangeFor(const Expr *E, const CXXForRangeStmt *FR) const {
    if (!isStdContainer(E->getType())) {
      return unknown("it is the range of a for loop over a type the pass does not trust");
    }
    const VarDecl *LV = FR->getLoopVariable();
    const QualType T = LV->getType();
    if (const auto *RT = T->getAs<LValueReferenceType>()) {
      return RT->getPointeeType().isConstQualified() ? read() : mutates("a loop variable binds its elements");
    }
    if (T->isReferenceType()) {
      return mutates("a loop variable binds its elements");
    }
    if (const auto *RD = T->getAsCXXRecordDecl(); RD != nullptr && !copySafe(RD)) {
      return unknown("its elements are copied by constructors overload resolution could pick");
    }
    return read();
  }

  // ---- locals ---------------------------------------------------------------

  [[nodiscard]] bool handledType(QualType T) const {
    if (T->isIntegralOrEnumerationType()) {
      return true;
    }
    if (isStdContainer(T)) {
      return true;
    }
    const auto *RD = T->getAsCXXRecordDecl();
    return RD != nullptr && RD->hasDefinition() && RD->isAggregate() && !RD->isUnion() && !RD->isLambda() &&
           S.inMainFile(RD);
  }

  // Whether the local qualifies on its own, and the verdict of its uses.
  [[nodiscard]] Verdict local(const VarDecl *VD) const {
    const QualType T = VD->getType();
    if (T.isConstQualified() || T->isReferenceType() || T.isVolatileQualified() || !handledType(T)) {
      return mutates("");
    }
    const auto *FD = dyn_cast_or_null<FunctionDecl>(VD->getParentFunctionOrMethod());
    if (FD == nullptr || FD->getBody() == nullptr) {
      return mutates("");
    }
    return uses(VD, FD->getBody());
  }

  void locals() {
    std::set<const DeclStmt *> Done;
    for (const VarDecl *VD : Cands.Locals) {
      const auto Parents = S.Ctx.getParents(*VD);
      const DeclStmt *DS = Parents.empty() ? nullptr : Parents[0].get<DeclStmt>();
      if (DS == nullptr || !Done.insert(DS).second) {
        continue;
      }
      std::vector<std::pair<const VarDecl *, Verdict>> Vars;
      bool All = true;
      for (const Decl *D : DS->decls()) {
        const auto *V = dyn_cast<VarDecl>(D);
        Verdict Vd =
            V != nullptr && std::ranges::find(Cands.Locals, V) != Cands.Locals.end() ? local(V) : mutates("");
        All = All && Vd.K == Kind::Read;
        Vars.emplace_back(V, std::move(Vd));
      }
      for (const auto &[V, Vd] : Vars) {
        if (V == nullptr) {
          continue;
        }
        const std::string Name = "'" + V->getNameAsString() + "' not made const: ";
        if (Vd.K == Kind::Unknown) {
          S.finding(V->getLocation(), Name + Vd.Why);
        } else if (Vd.K == Kind::Read && !All) {
          S.finding(V->getLocation(), Name + "its declaration declares a variable that is modified");
        }
      }
      if (!All) {
        continue;
      }
      const SourceLocation Begin = DS->getBeginLoc();
      if (!S.inMainFile(Begin) || !S.inMainFile(DS->getEndLoc())) {
        S.finding(Begin, "'" + Vars.front().first->getNameAsString() +
                             "' not made const: declared inside a macro expansion");
        continue;
      }
      S.insertBefore(Begin, "const ");
    }
  }
};

void run(cxxr::Session &S) {
  ConstPass P(S);
  P.run();
}

const cxxr::RegisterPass Reg("const", "unmodified locals and T& parameters -> const", run);

} // namespace
