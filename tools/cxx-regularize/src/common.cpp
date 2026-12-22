// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"

#include "clang/AST/DeclTemplate.h"
#include "clang/AST/ExprCXX.h"
#include "clang/AST/ExprConcepts.h"
#include "clang/AST/ParentMapContext.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/AST/StmtCXX.h"
#include "clang/AST/Type.h"
#include "clang/Lex/Lexer.h"
#include "llvm/ADT/StringExtras.h"

#include <algorithm>
#include <array>
#include <cctype>

using namespace clang;

namespace cxxr {

namespace {

std::string upper(llvm::StringRef S) {
  std::string Out;
  for (const char C : S) {
    Out += C == '-' ? '-' : static_cast<char>(std::toupper(static_cast<unsigned char>(C)));
  }
  return Out;
}

} // namespace

Session::Session(ASTContext &Ctx, Rewriter &R, const std::string &PassName, const Options &Opts)
    : Ctx(Ctx), SM(Ctx.getSourceManager()), LO(Ctx.getLangOpts()), Opts(Opts), R(R),
      Rule("RW-CXX-" + upper(PassName)) {}

void Session::finding(SourceLocation Loc, const std::string &Message) {
  const PresumedLoc P = SM.getPresumedLoc(SM.getExpansionLoc(Loc));
  Finding F;
  if (P.isValid()) {
    F.File = P.getFilename();
    F.Line = P.getLine();
    F.Col = P.getColumn();
  }
  F.Rule = Rule;
  F.Message = Message;
  Findings.push_back(std::move(F));
}

bool Session::inMainFile(SourceLocation Loc) const {
  return Loc.isValid() && Loc.isFileID() && SM.isInMainFile(Loc);
}

bool Session::inMainFile(const Decl *D) const {
  return D != nullptr && SM.isInMainFile(SM.getExpansionLoc(D->getLocation()));
}

CharSourceRange Session::fileRange(SourceRange TR) const {
  if (TR.isInvalid()) {
    return {};
  }
  const SourceLocation B = TR.getBegin();
  const SourceLocation E = TR.getEnd();
  if (B.isFileID() && E.isFileID()) {
    if (!SM.isInMainFile(B) || !SM.isInMainFile(E)) {
      return {};
    }
    const CharSourceRange CR = CharSourceRange::getCharRange(B, Lexer::getLocForEndOfToken(E, 0, SM, LO));
    if (SM.getFileOffset(CR.getBegin()) > SM.getFileOffset(CR.getEnd())) {
      return {};
    }
    return CR;
  }
  // A range that begins or ends in a macro is usable only when it covers
  // whole macro expansions at its ends: then the macro's invocation stands
  // for the node. Macro arguments are refused: an argument may be expanded
  // more than once, and one edit of its text would change every copy.
  if ((B.isMacroID() && SM.isMacroArgExpansion(B)) || (E.isMacroID() && SM.isMacroArgExpansion(E))) {
    return {};
  }
  const CharSourceRange CR = Lexer::makeFileCharRange(CharSourceRange::getTokenRange(TR), SM, LO);
  if (CR.isInvalid() || !SM.isInMainFile(CR.getBegin())) {
    return {};
  }
  return CR;
}

std::string Session::text(CharSourceRange CR) const {
  if (CR.isInvalid()) {
    return {};
  }
  return Lexer::getSourceText(CR, SM, LO).str();
}

std::string Session::text(SourceRange TR) const { return text(fileRange(TR)); }

std::string Session::text(const Stmt *S) const {
  return S == nullptr ? std::string() : text(S->getSourceRange());
}

bool Session::claim(unsigned Begin, unsigned End, const std::string &Text, bool &Duplicate) {
  Duplicate = false;
  auto It = Edits.lower_bound(Begin);
  if (It != Edits.end() && It->first == Begin && It->second.first == End) {
    // The same range edited twice: harmless only when the text agrees (a
    // node reached twice), refused otherwise.
    Duplicate = It->second.second == Text;
    return Duplicate;
  }
  // Insertions (empty ranges) at the same offset are allowed in sequence.
  if (It != Edits.end() && It->first < End) {
    return false;
  }
  if (It != Edits.begin()) {
    const auto Prev = std::prev(It);
    if (Prev->second.first > Begin) {
      return false;
    }
  }
  if (Begin != End) {
    Edits.emplace(Begin, std::make_pair(End, Text));
  }
  return true;
}

bool Session::replace(CharSourceRange CR, const std::string &Text) {
  if (CR.isInvalid() || !CR.getBegin().isFileID() || !CR.getEnd().isFileID() ||
      !SM.isInMainFile(CR.getBegin())) {
    return false;
  }
  const unsigned B = SM.getFileOffset(CR.getBegin());
  const unsigned E = SM.getFileOffset(CR.getEnd());
  if (text(CR) == Text) {
    return true;
  }
  bool Duplicate = false;
  if (!claim(B, E, Text, Duplicate)) {
    return false;
  }
  if (Duplicate) {
    return true;
  }
  if (R.ReplaceText(CR.getBegin(), E - B, Text)) {
    return false;
  }
  ++Changes;
  return true;
}

bool Session::replace(SourceRange TR, const std::string &Text) { return replace(fileRange(TR), Text); }

bool Session::insertBefore(SourceLocation Loc, const std::string &Text) {
  if (!inMainFile(Loc)) {
    return false;
  }
  const unsigned Off = SM.getFileOffset(Loc);
  bool Duplicate = false;
  if (!claim(Off, Off, Text, Duplicate)) {
    return false;
  }
  if (R.InsertTextBefore(Loc, Text)) {
    return false;
  }
  ++Changes;
  return true;
}

bool Session::insertAfterToken(SourceLocation TokenLoc, const std::string &Text) {
  if (!inMainFile(TokenLoc)) {
    return false;
  }
  const SourceLocation After = Lexer::getLocForEndOfToken(TokenLoc, 0, SM, LO);
  const unsigned Off = SM.getFileOffset(After);
  bool Duplicate = false;
  if (!claim(Off, Off, Text, Duplicate)) {
    return false;
  }
  if (R.InsertTextAfter(After, Text)) {
    return false;
  }
  ++Changes;
  return true;
}

bool Session::mainIncludesRuntime() const {
  const llvm::StringRef Buf = SM.getBufferData(SM.getMainFileID());
  llvm::SmallVector<llvm::StringRef, 0> Lines;
  Buf.split(Lines, '\n');
  for (llvm::StringRef L : Lines) {
    L = L.trim();
    if (!L.consume_front("#")) {
      continue;
    }
    L = L.ltrim();
    if (!L.consume_front("include")) {
      continue;
    }
    if (L.ltrim() == "\"charybdis.hpp\"") {
      return true;
    }
  }
  return false;
}

void Session::ensureRuntime() {
  if (RuntimeEnsured) {
    return;
  }
  RuntimeEnsured = true;
  if (mainIncludesRuntime()) {
    return;
  }
  const SourceLocation Start = SM.getLocForStartOfFile(SM.getMainFileID());
  // Not through insertBefore: the include is not an edit of a construct and
  // may share offset 0 with one.
  R.InsertTextBefore(Start, "#include \"charybdis.hpp\"\n");
  ++Changes;
}

const Stmt *Session::parentStmt(const Stmt *S) const {
  const auto Parents = Ctx.getParents(*S);
  if (Parents.empty()) {
    return nullptr;
  }
  return Parents[0].get<Stmt>();
}

const FunctionDecl *Session::enclosingFunction(const Stmt *S) const {
  DynTypedNodeList Parents = Ctx.getParents(*S);
  while (!Parents.empty()) {
    const DynTypedNode &P = Parents[0];
    if (const auto *FD = P.get<FunctionDecl>()) {
      return FD;
    }
    if (const auto *LE = P.get<LambdaExpr>()) {
      return LE->getCallOperator();
    }
    Parents = Ctx.getParents(P);
  }
  return nullptr;
}

std::vector<PassInfo> &passes() {
  static std::vector<PassInfo> Registry;
  return Registry;
}

RegisterPass::RegisterPass(const char *Name, const char *Summary, void (*Run)(Session &)) {
  passes().push_back(PassInfo{.Name = Name, .Summary = Summary, .Run = Run});
}

// ---- Rebuilder --------------------------------------------------------------

namespace {

class TopLevelVisitor : public RecursiveASTVisitor<TopLevelVisitor> {
public:
  TopLevelVisitor(Session &S, const std::function<void(const Stmt *)> &F) : S(S), F(F) {}

  bool TraverseDecl(Decl *D) {
    if (D == nullptr || D->isImplicit()) {
      return true;
    }
    if (const auto *FD = dyn_cast<FunctionDecl>(D)) {
      if (FD->doesThisDeclarationHaveABody() && FD->getBody() != nullptr && S.inMainFile(FD)) {
        // Everything nested (lambdas, local classes) is inside this body.
        F(FD->getBody());
        return true;
      }
    }
    if (const auto *VD = dyn_cast<VarDecl>(D)) {
      if (!isa<ParmVarDecl>(VD) && !VD->isLocalVarDecl() && VD->hasInit() && S.inMainFile(VD)) {
        F(VD->getInit());
      }
    }
    if (const auto *FD = dyn_cast<FieldDecl>(D)) {
      if (FD->hasInClassInitializer() && FD->getInClassInitializer() != nullptr && S.inMainFile(FD)) {
        F(FD->getInClassInitializer());
      }
    }
    return RecursiveASTVisitor::TraverseDecl(D);
  }

private:
  Session &S;
  const std::function<void(const Stmt *)> &F;
};

} // namespace

void forEachTopLevelCode(Session &S, const std::function<void(const Stmt *)> &F) {
  TopLevelVisitor V(S, F);
  V.TraverseDecl(S.Ctx.getTranslationUnitDecl());
}

bool isUnevaluatedOrConstant(const Stmt *S) {
  if (isa<UnaryExprOrTypeTraitExpr, CXXNoexceptExpr, ConstantExpr, RequiresExpr, ConceptSpecializationExpr>(
          S)) {
    return true;
  }
  if (const auto *T = dyn_cast<CXXTypeidExpr>(S)) {
    return !T->isPotentiallyEvaluated();
  }
  return false;
}

std::vector<const Stmt *> writtenChildren(const Stmt *S) {
  std::vector<const Stmt *> Out;
  if (const auto *FR = dyn_cast<CXXForRangeStmt>(S)) {
    const std::array<const Stmt *, 3> Parts = {FR->getInit(), FR->getRangeInit(), FR->getBody()};
    for (const Stmt *C : Parts) {
      if (C != nullptr) {
        Out.push_back(C);
      }
    }
    return Out;
  }
  if (const auto *OC = dyn_cast<CXXOperatorCallExpr>(S)) {
    // The callee is the operator's token(s) (for `a[i]`, the brackets
    // around the index): not an operand.
    for (const Expr *A : OC->arguments()) {
      Out.push_back(A);
    }
    return Out;
  }
  if (const auto *ILE = dyn_cast<InitListExpr>(S)) {
    // The syntactic form is what is written.
    if (const InitListExpr *Syn = ILE->getSyntacticForm()) {
      S = Syn;
    }
  }
  for (const Stmt *C : S->children()) {
    if (C != nullptr) {
      Out.push_back(C);
    }
  }
  return Out;
}

std::optional<std::string> Rebuilder::text(const Stmt *Node) {
  const CharSourceRange R = S.fileRange(Node->getSourceRange());
  if (Opaque && Opaque(Node)) {
    if (R.isValid()) {
      return S.text(R);
    }
    return std::nullopt;
  }
  if (std::optional<std::string> New = O(Node, *this)) {
    if (R.isValid() && !isUnwritable(New)) {
      return New;
    }
    finding(Node->getBeginLoc(), "not rewritten: written inside a macro expansion");
    return std::nullopt;
  }
  if (R.isInvalid()) {
    // Not writable; fine as long as nothing inside would change.
    for (const Stmt *C : writtenChildren(Node)) {
      if (changes(C)) {
        finding(Node->getBeginLoc(), "not rewritten: written inside a macro expansion");
        return std::nullopt;
      }
    }
    return std::nullopt;
  }
  return splice(Node, R);
}

std::optional<std::string> Rebuilder::splice(const Stmt *Node, CharSourceRange R) {
  struct Piece {
    unsigned Begin;
    unsigned End;
    const Stmt *Child;
  };
  std::vector<Piece> Pieces;
  const unsigned NB = S.SM.getFileOffset(R.getBegin());
  const unsigned NE = S.SM.getFileOffset(R.getEnd());
  bool Lost = false;
  for (const Stmt *C : writtenChildren(Node)) {
    const CharSourceRange CR = S.fileRange(C->getSourceRange());
    if (CR.isInvalid()) {
      if (changes(C)) {
        Lost = true;
      }
      continue;
    }
    const unsigned B = S.SM.getFileOffset(CR.getBegin());
    const unsigned E = S.SM.getFileOffset(CR.getEnd());
    if (B < NB || E > NE) {
      if (changes(C)) {
        Lost = true;
      }
      continue;
    }
    Pieces.push_back(Piece{.Begin = B, .End = E, .Child = C});
  }
  std::ranges::stable_sort(Pieces, [](const Piece &A, const Piece &B) { return A.Begin < B.Begin; });
  const llvm::StringRef Buf = S.SM.getBufferData(S.SM.getMainFileID());
  std::string Out;
  unsigned Pos = NB;
  for (const Piece &P : Pieces) {
    if (P.Begin < Pos) {
      // Overlapping children (implicit nodes sharing a range): keep the
      // first, unless the dropped one would change.
      if (changes(P.Child)) {
        Lost = true;
      }
      continue;
    }
    Out += Buf.substr(Pos, P.Begin - Pos).str();
    std::optional<std::string> T = text(P.Child);
    Out += T ? *T : Buf.substr(P.Begin, P.End - P.Begin).str();
    Pos = P.End;
  }
  Out += Buf.substr(Pos, NE - Pos).str();
  if (Lost) {
    finding(Node->getBeginLoc(), "not rewritten: part of it is written inside a macro expansion");
  }
  return Out;
}

std::optional<std::string> Rebuilder::arg(const Expr *E) {
  const Expr *Inner = E;
  while (const auto *P = dyn_cast<ParenExpr>(Inner)) {
    const auto *BO = dyn_cast<BinaryOperator>(P->getSubExpr()->IgnoreImplicit());
    if (BO != nullptr && BO->getOpcode() == BO_Comma) {
      break;
    }
    // Parentheses written by a macro stay: the macro's invocation stands
    // for the whole parenthesised expression.
    if (P->getLParen().isMacroID() || P->getRParen().isMacroID()) {
      break;
    }
    Inner = P->getSubExpr();
  }
  return text(Inner);
}

const std::string &Rebuilder::unwritable() {
  static const std::string Sentinel("\0unwritable", 11);
  return Sentinel;
}

bool Rebuilder::changes(const Stmt *Node) {
  if (Opaque && Opaque(Node)) {
    return false;
  }
  const bool Was = Dry;
  Dry = true;
  bool Changed = false;
  if (const std::optional<std::string> New = O(Node, *this)) {
    // An override that reproduces the original text changes nothing.
    const CharSourceRange R = S.fileRange(Node->getSourceRange());
    Changed = R.isInvalid() || isUnwritable(New) || *New != S.text(R);
  } else {
    Changed = std::ranges::any_of(writtenChildren(Node), [&](const Stmt *C) { return changes(C); });
  }
  Dry = Was;
  return Changed;
}

void Rebuilder::finding(SourceLocation Loc, const std::string &Message) {
  if (!Dry) {
    S.finding(Loc, Message);
  }
}

bool Rebuilder::apply(const Stmt *Node) {
  const bool Changed = changes(Node);
  // Rebuilt even when nothing changes, so that the override's findings are
  // recorded.
  const std::optional<std::string> New = text(Node);
  if (!Changed || !New) {
    return false;
  }
  if (!S.replace(Node->getSourceRange(), *New)) {
    S.finding(Node->getBeginLoc(), "not rewritten: the edit overlaps another edit");
    return false;
  }
  return true;
}

// ---- Types and literals -------------------------------------------------------

namespace {

std::optional<std::string> spellBuiltin(const BuiltinType *B) {
  switch (B->getKind()) {
  case BuiltinType::Void:
    return "void";
  case BuiltinType::Bool:
    return "bool";
  case BuiltinType::Char_S:
  case BuiltinType::Char_U:
    return "char";
  case BuiltinType::SChar:
    return "std::int8_t";
  case BuiltinType::UChar:
    return "std::uint8_t";
  case BuiltinType::Short:
    return "std::int16_t";
  case BuiltinType::UShort:
    return "std::uint16_t";
  case BuiltinType::Int:
    return "std::int32_t";
  case BuiltinType::UInt:
    return "std::uint32_t";
  case BuiltinType::Long:
    return "std::int64_t";
  case BuiltinType::ULong:
    return "std::uint64_t";
  case BuiltinType::Float:
    return "float";
  case BuiltinType::Double:
    return "double";
  case BuiltinType::NullPtr:
    return "std::nullptr_t";
  default:
    // long long, __int128, long double, char8_t...: no spelling that names
    // the same type in the subset's vocabulary.
    return std::nullopt;
  }
}

// The name of a record or enumeration as it can be written anywhere its
// declaration is visible: qualified at namespace scope, plain inside a
// function.
std::optional<std::string> declName(const NamedDecl *D) {
  if (D->getDeclName().isEmpty() || D->getName().empty()) {
    return std::nullopt;
  }
  if (D->getDeclContext()->isFunctionOrMethod()) {
    return D->getNameAsString();
  }
  // A member of a function-local class has no name outside that function
  // that the printer below could spell.
  for (const DeclContext *DC = D->getDeclContext(); DC != nullptr; DC = DC->getParent()) {
    if (DC->isFunctionOrMethod()) {
      return std::nullopt;
    }
  }
  // Names reserved to the implementation (`__gnu_cxx::__normal_iterator`)
  // are not a spelling a program may rely on.
  for (const DeclContext *DC = D->getDeclContext(); DC != nullptr; DC = DC->getParent()) {
    const auto *ND = dyn_cast<NamedDecl>(DC);
    const auto *NS = dyn_cast<NamespaceDecl>(DC);
    if (NS != nullptr && NS->isInline()) {
      continue; // std::__cxx11 is not written
    }
    if (ND != nullptr && ND->getIdentifier() != nullptr && ND->getName().starts_with("_")) {
      return std::nullopt;
    }
  }
  if (D->getName().starts_with("_")) {
    return std::nullopt;
  }
  // Anonymous and inline namespaces are not written: `(anonymous
  // namespace)::P` is not C++, and P names the same entity in this unit.
  PrintingPolicy Policy(D->getASTContext().getLangOpts());
  Policy.SuppressUnwrittenScope = true;
  std::string Out;
  llvm::raw_string_ostream OS(Out);
  D->printQualifiedName(OS, Policy);
  return Out;
}

// Whether the template argument is the type std::Name<Expected...>.
bool isStdSpec(const TemplateArgument &A, llvm::StringRef Name, std::initializer_list<QualType> Expected,
               const ASTContext &Ctx) {
  if (A.getKind() != TemplateArgument::Type) {
    return false;
  }
  const auto *Spec = dyn_cast_or_null<ClassTemplateSpecializationDecl>(A.getAsType()->getAsRecordDecl());
  if (Spec == nullptr || !Spec->isInStdNamespace() || Spec->getName() != Name ||
      Spec->getTemplateArgs().size() != Expected.size()) {
    return false;
  }
  unsigned I = 0;
  for (const QualType E : Expected) {
    const TemplateArgument &Arg = Spec->getTemplateArgs()[I++];
    if (Arg.getKind() != TemplateArgument::Type || !Ctx.hasSameType(Arg.getAsType(), E)) {
      return false;
    }
  }
  return true;
}

// Whether the template argument is std::allocator<std::pair<const K, V>>.
bool isAllocatorOfPair(const TemplateArgument &A, QualType ConstK, QualType V, const ASTContext &Ctx) {
  if (A.getKind() != TemplateArgument::Type) {
    return false;
  }
  const auto *Spec = dyn_cast_or_null<ClassTemplateSpecializationDecl>(A.getAsType()->getAsRecordDecl());
  if (Spec == nullptr || !Spec->isInStdNamespace() || Spec->getName() != "allocator" ||
      Spec->getTemplateArgs().size() != 1) {
    return false;
  }
  return isStdSpec(Spec->getTemplateArgs()[0], "pair", {ConstK, V}, Ctx);
}

// The arguments of a std template that its spelling below omits are its
// defaults: std::map<K, V> does not name std::map<K, V, Cmp>.
bool omitsOnlyDefaults(llvm::StringRef N, const TemplateArgumentList &Args, unsigned Keep,
                       const ASTContext &Ctx) {
  const unsigned Size = Args.size();
  if (Size <= Keep) {
    return true;
  }
  auto Ty = [&](unsigned I) {
    return Args[I].getKind() == TemplateArgument::Type ? Args[I].getAsType() : QualType();
  };
  const QualType T0 = Ty(0);
  if (T0.isNull()) {
    return false;
  }
  if (N == "vector" || N == "deque" || N == "list") {
    return Size == 2 && isStdSpec(Args[1], "allocator", {T0}, Ctx);
  }
  if (N == "unique_ptr") {
    return Size == 2 && isStdSpec(Args[1], "default_delete", {T0}, Ctx);
  }
  if (N == "set") {
    return Size == 3 && isStdSpec(Args[1], "less", {T0}, Ctx) && isStdSpec(Args[2], "allocator", {T0}, Ctx);
  }
  if (N == "unordered_set") {
    return Size == 4 && isStdSpec(Args[1], "hash", {T0}, Ctx) && isStdSpec(Args[2], "equal_to", {T0}, Ctx) &&
           isStdSpec(Args[3], "allocator", {T0}, Ctx);
  }
  if (N == "map" || N == "unordered_map") {
    const QualType Pair = Ty(0).withConst();
    if (N == "map") {
      return Size == 4 && isStdSpec(Args[2], "less", {T0}, Ctx) &&
             Args[3].getKind() == TemplateArgument::Type && isAllocatorOfPair(Args[3], Pair, Ty(1), Ctx);
    }
    return Size == 5 && isStdSpec(Args[2], "hash", {T0}, Ctx) && isStdSpec(Args[3], "equal_to", {T0}, Ctx) &&
           isAllocatorOfPair(Args[4], Pair, Ty(1), Ctx);
  }
  if (N == "span") {
    return true;
  }
  return false;
}

std::optional<std::string> spellTemplateArg(const TemplateArgument &A, const ASTContext &Ctx) {
  switch (A.getKind()) {
  case TemplateArgument::Type:
    return spellType(A.getAsType(), Ctx);
  case TemplateArgument::Integral: {
    if (A.getIntegralType()->isEnumeralType()) {
      // An enumerator's value is not an argument of enumeration type.
      return std::nullopt;
    }
    llvm::SmallString<24> S;
    A.getAsIntegral().toString(S);
    return S.str().str();
  }
  default:
    return std::nullopt;
  }
}

std::optional<std::string> spellRecord(const RecordType *RT, const ASTContext &Ctx) {
  const RecordDecl *RD = RT->getDecl();
  if (const auto *CXX = dyn_cast<CXXRecordDecl>(RD); CXX != nullptr && CXX->isLambda()) {
    return std::nullopt;
  }
  const auto *Spec = dyn_cast<ClassTemplateSpecializationDecl>(RD);
  if (Spec == nullptr) {
    return declName(RD);
  }
  const std::optional<std::string> QName = declName(Spec);
  if (!QName) {
    return std::nullopt;
  }
  const std::string &Name = *QName;
  const TemplateArgumentList &Args = Spec->getTemplateArgs();
  const bool InStd = RD->isInStdNamespace();
  auto Arg = [&](unsigned I) { return spellTemplateArg(Args[I], Ctx); };
  if (InStd) {
    const llvm::StringRef N = Spec->getName();
    if (N == "basic_string" || N == "basic_string_view") {
      if (Args.size() > 0 && Args[0].getKind() == TemplateArgument::Type &&
          Args[0].getAsType()->isSpecificBuiltinType(BuiltinType::Char_S) && Args.size() >= 2 &&
          isStdSpec(Args[1], "char_traits", {Args[0].getAsType()}, Ctx) &&
          (N == "basic_string_view" ||
           (Args.size() == 3 && isStdSpec(Args[2], "allocator", {Args[0].getAsType()}, Ctx)))) {
        return N == "basic_string" ? "std::string" : "std::string_view";
      }
      return std::nullopt;
    }
    unsigned Keep = 0;
    if (N == "vector" || N == "optional" || N == "unique_ptr" || N == "shared_ptr" || N == "deque" ||
        N == "list" || N == "set" || N == "unordered_set") {
      Keep = 1;
    } else if (N == "array" || N == "pair" || N == "map" || N == "unordered_map") {
      Keep = 2;
    } else if (N == "span") {
      const llvm::APSInt Extent = Args[1].getAsIntegral();
      Keep = Extent.isMaxValue() ? 1 : 2;
    } else {
      return std::nullopt;
    }
    if (!omitsOnlyDefaults(N, Args, Keep, Ctx)) {
      return std::nullopt;
    }
    std::string Out = "std::" + N.str() + "<";
    for (unsigned I = 0; I < Keep && I < Args.size(); ++I) {
      const std::optional<std::string> A = Arg(I);
      if (!A) {
        return std::nullopt;
      }
      Out += (I > 0 ? ", " : "") + *A;
    }
    return Out + ">";
  }
  std::string Out = Name + "<";
  for (unsigned I = 0; I < Args.size(); ++I) {
    const std::optional<std::string> A = Arg(I);
    if (!A) {
      return std::nullopt;
    }
    Out += (I > 0 ? ", " : "") + *A;
  }
  return Out + ">";
}

} // namespace

bool namesSize(QualType T) {
  QualType Cur = T;
  while (const auto *TT = Cur->getAs<TypedefType>()) {
    const llvm::StringRef N = TT->getDecl()->getName();
    if (N == "size_t" || N == "size_type") {
      return true;
    }
    Cur = TT->desugar();
  }
  return false;
}

std::optional<std::string> spellType(QualType T, const ASTContext &Ctx) {
  if (T.isNull() || T->isDependentType() || T.isVolatileQualified()) {
    return std::nullopt;
  }
  const bool Const = T.isConstQualified();
  const std::string Prefix = Const ? "const " : "";
  if (const auto *PT = T->getAs<PointerType>()) {
    const QualType P = PT->getPointeeType();
    if (P->isFunctionType()) {
      return std::nullopt;
    }
    const std::optional<std::string> S = spellType(P, Ctx);
    if (!S) {
      return std::nullopt;
    }
    return *S + "*" + (Const ? " const" : "");
  }
  if (const auto *RT = T->getAs<ReferenceType>()) {
    const QualType P = RT->getPointeeTypeAsWritten();
    if (P->isFunctionType()) {
      return std::nullopt;
    }
    const std::optional<std::string> S = spellType(P, Ctx);
    if (!S) {
      return std::nullopt;
    }
    return *S + (isa<LValueReferenceType>(RT) ? "&" : "&&");
  }
  const QualType C = T.getCanonicalType();
  if (const auto *B = dyn_cast<BuiltinType>(C)) {
    if (B->getKind() == BuiltinType::ULong && namesSize(T)) {
      return Prefix + "std::size_t";
    }
    const std::optional<std::string> S = spellBuiltin(B);
    if (!S) {
      return std::nullopt;
    }
    return Prefix + *S;
  }
  if (const auto *ET = dyn_cast<EnumType>(C)) {
    const std::optional<std::string> S = declName(ET->getDecl());
    if (!S) {
      return std::nullopt;
    }
    return Prefix + *S;
  }
  if (const auto *RT = dyn_cast<RecordType>(C)) {
    const std::optional<std::string> S = spellRecord(RT, Ctx);
    if (!S) {
      return std::nullopt;
    }
    return Prefix + *S;
  }
  return std::nullopt;
}

bool isPlainInteger(QualType T) {
  const auto *B = dyn_cast<BuiltinType>(T.getCanonicalType());
  if (B == nullptr) {
    return false;
  }
  switch (B->getKind()) {
  case BuiltinType::Bool:
  case BuiltinType::Char_S:
  case BuiltinType::Char_U:
  case BuiltinType::SChar:
  case BuiltinType::UChar:
  case BuiltinType::Short:
  case BuiltinType::UShort:
  case BuiltinType::Int:
  case BuiltinType::UInt:
  case BuiltinType::Long:
  case BuiltinType::ULong:
    return true;
  default:
    return false;
  }
}

namespace {

// Values are compared as 128-bit signed integers, which hold every value of
// every type the passes handle.
llvm::APSInt wide(const llvm::APSInt &V) {
  if (V.isSigned()) {
    return llvm::APSInt(V.sext(128), false);
  }
  return llvm::APSInt(V.zext(128), false);
}

bool fits(const llvm::APSInt &V, unsigned Width, bool Signed) {
  const llvm::APSInt Min = llvm::APSInt::getMinValue(Width, !Signed);
  const llvm::APSInt Max = llvm::APSInt::getMaxValue(Width, !Signed);
  return llvm::APSInt::compareValues(V, Min) >= 0 && llvm::APSInt::compareValues(V, Max) <= 0;
}

} // namespace

std::optional<std::string> spellLiteral(const llvm::APSInt &V, QualType T, const ASTContext &Ctx) {
  const auto *B = dyn_cast<BuiltinType>(T.getCanonicalType());
  if (B == nullptr) {
    return std::nullopt;
  }
  if (B->getKind() == BuiltinType::Bool) {
    if (V == 0) {
      return "false";
    }
    if (V == 1) {
      return "true";
    }
    return std::nullopt;
  }
  const unsigned Width = Ctx.getIntWidth(T);
  const bool Signed = T->isSignedIntegerType();
  if (!fits(V, Width, Signed)) {
    return std::nullopt;
  }
  llvm::SmallString<40> Digits;
  V.toString(Digits);
  std::string D = Digits.str().str();
  switch (B->getKind()) {
  case BuiltinType::Int:
    if (llvm::APSInt::compareValues(V, llvm::APSInt::getMinValue(32, false)) == 0) {
      return "std::numeric_limits<std::int32_t>::min()";
    }
    return D;
  case BuiltinType::UInt:
    return D + "U";
  case BuiltinType::Long:
    if (llvm::APSInt::compareValues(V, llvm::APSInt::getMinValue(64, false)) == 0) {
      return "std::numeric_limits<std::int64_t>::min()";
    }
    return D + "L";
  case BuiltinType::ULong:
    return D + (namesSize(T) ? "UZ" : "UL");
  case BuiltinType::SChar:
  case BuiltinType::UChar:
  case BuiltinType::Short:
  case BuiltinType::UShort: {
    const std::optional<std::string> S = spellType(T.getUnqualifiedType(), Ctx);
    if (!S) {
      return std::nullopt;
    }
    return *S + "{" + D + "}";
  }
  default:
    return std::nullopt;
  }
}

std::optional<llvm::APSInt> literalValue(const Expr *E, const ASTContext &Ctx) {
  E = E->IgnoreParenImpCasts();
  if (const auto *IL = dyn_cast<IntegerLiteral>(E)) {
    return wide(llvm::APSInt(IL->getValue(), IL->getType()->isUnsignedIntegerType()));
  }
  if (const auto *CL = dyn_cast<CharacterLiteral>(E)) {
    if (CL->getKind() != CharacterLiteralKind::Ascii) {
      return std::nullopt;
    }
    // The value of a character literal of type char is the char's value.
    const unsigned W = Ctx.getIntWidth(CL->getType());
    const llvm::APInt Bits = llvm::APInt(64, CL->getValue()).trunc(W);
    return wide(llvm::APSInt(Bits, !CL->getType()->isSignedIntegerType()));
  }
  if (const auto *BL = dyn_cast<CXXBoolLiteralExpr>(E)) {
    return wide(llvm::APSInt(llvm::APInt(8, BL->getValue() ? 1 : 0), true));
  }
  if (const auto *UO = dyn_cast<UnaryOperator>(E); UO != nullptr && UO->getOpcode() == UO_Minus) {
    const auto *Sub = dyn_cast<IntegerLiteral>(UO->getSubExpr()->IgnoreParenImpCasts());
    if (Sub == nullptr || Sub->getType()->isUnsignedIntegerType()) {
      // Negation of an unsigned literal wraps in its type: not a literal.
      return std::nullopt;
    }
    llvm::APSInt Neg = -wide(llvm::APSInt(Sub->getValue(), true));
    Neg.setIsUnsigned(false);
    return Neg;
  }
  return std::nullopt;
}

std::string quoteBytes(llvm::StringRef Bytes) {
  std::string Out = "\"";
  for (const char Ch : Bytes) {
    const auto C = static_cast<unsigned char>(Ch);
    switch (C) {
    case '\\':
      Out += "\\\\";
      break;
    case '"':
      Out += "\\\"";
      break;
    case '\n':
      Out += "\\n";
      break;
    case '\t':
      Out += "\\t";
      break;
    case '\r':
      Out += "\\r";
      break;
    default:
      if (C >= 0x20 && C < 0x7f) {
        Out += static_cast<char>(C);
      } else {
        // Always three octal digits, so a following digit is not absorbed.
        Out += '\\';
        Out += static_cast<char>('0' + ((C >> 6) & 7));
        Out += static_cast<char>('0' + ((C >> 3) & 7));
        Out += static_cast<char>('0' + (C & 7));
      }
    }
  }
  return Out + "\"";
}

bool hasEffects(const Expr *E, const ASTContext &Ctx) {
  return E->HasSideEffects(Ctx, /*IncludePossibleEffects=*/true);
}

namespace {
void collectRefs(const Stmt *S, const ValueDecl *D, std::vector<const DeclRefExpr *> &Out) {
  if (S == nullptr) {
    return;
  }
  if (const auto *DRE = dyn_cast<DeclRefExpr>(S); DRE != nullptr && DRE->getDecl() == D) {
    Out.push_back(DRE);
  }
  for (const Stmt *C : S->children()) {
    collectRefs(C, D, Out);
  }
}
} // namespace

std::vector<const DeclRefExpr *> refsTo(const Stmt *S, const ValueDecl *D) {
  std::vector<const DeclRefExpr *> Out;
  collectRefs(S, D, Out);
  return Out;
}

bool isPureRead(const DeclRefExpr *Ref, const Session &S) {
  const Stmt *Cur = Ref;
  while (true) {
    const Stmt *P = S.parentStmt(Cur);
    if (P == nullptr) {
      return false;
    }
    if (isa<ParenExpr>(P)) {
      Cur = P;
      continue;
    }
    if (const auto *ICE = dyn_cast<ImplicitCastExpr>(P)) {
      return ICE->getCastKind() == CK_LValueToRValue;
    }
    // sizeof / alignof: unevaluated.
    return isa<UnaryExprOrTypeTraitExpr>(P);
  }
}

bool isModifiedOrEscapes(const VarDecl *V, const Stmt *Body, const Session &S) {
  const std::vector<const DeclRefExpr *> Refs = refsTo(Body, V);
  return std::ranges::any_of(Refs, [&](const DeclRefExpr *Ref) {
    return Ref->refersToEnclosingVariableOrCapture() || !isPureRead(Ref, S);
  });
}

} // namespace cxxr
