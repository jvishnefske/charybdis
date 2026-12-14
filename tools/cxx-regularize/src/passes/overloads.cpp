// Pass overloads: overloaded free functions get distinct names derived from
// their parameter types, and every reference is renamed to the overload
// clang resolved (docs/cxx-passes.md). Rust has no overloading
// (docs/bijection.md section 7).
//
//   int max(int a, int b);  long max(long a, long b);  max(1, 2); max(3L, 4L);
//   ->
//   int max_i32_i32(int a, int b);  long max_i64_i64(long a, long b);
//   max_i32_i32(1, 2); max_i64_i64(3L, 4L);
//
// The name scheme: the old name, then one code per parameter, joined by
// `_` (`f_void` for no parameter, a trailing `_va` for `...`):
//   bool char i8 i16 i32 i64 u8 u16 u32 u64 usize (std::size_t as spelled)
//   ll ull (long long) f32 f64 f80, wchar c8 c16 c32;
//   a struct or enumeration by its name, a class template specialization by
//   its name and argument codes (std::string is `string`);
//   `ref_` / `cref_` / `rref_` / `ptr_` / `cptr_` before the referenced type.
//
// Why the program is the same program:
//
// * Every reference to a function names the declaration clang resolved.
//   The pass renames the declarations of each overload and exactly the
//   references clang bound to it, so each reference is spelled with a name
//   that only its own function carries: the new names are fresh (no token
//   of the translation unit is spelled like them, so no declaration and no
//   macro has them). Lookup of the new name at a reference finds the
//   renamed function through the same scopes or associated namespaces the
//   old name found it through, and nothing else; overload resolution with
//   one viable candidate picks it.
// * References that keep the old name are unaffected: the pass refuses a
//   group when any unqualified reference written after the group's first
//   declaration resolves the old name to a function outside the group (the
//   renaming could let lookup for it continue past the group's scope and
//   find new candidates), when a template of the same name in the same
//   scope competes, and when a using-declaration names a member.
// * What could observe the name itself is refused: __func__,
//   __PRETTY_FUNCTION__ and std::source_location in a member's body, a
//   member used as a template argument (it appears in the specialization's
//   pretty name), a reference from a header or a macro, a dependent call
//   (resolved per instantiation), C language linkage, and external linkage
//   without whole-program knowledge (other translation units call the old
//   name).
//
// Out of scope: methods, operators, constructors, templates.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#include "common.hpp"

#include "clang/AST/DeclCXX.h"
#include "clang/AST/DeclTemplate.h"
#include "clang/AST/ExprCXX.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/Lex/Lexer.h"

#include <algorithm>
#include <map>
#include <set>

using namespace clang;

namespace {

using Key = std::pair<const DeclContext *, DeclarationName>;

class Collector : public RecursiveASTVisitor<Collector> {
public:
  std::map<Key, std::set<const FunctionDecl *>> Functions;
  std::set<Key> Templates;
  std::vector<const DeclRefExpr *> Refs;
  std::vector<const UnresolvedLookupExpr *> Lookups;
  std::vector<const UsingShadowDecl *> Shadows;
  std::set<const Decl *> TemplateArgs;

  [[nodiscard]] bool shouldVisitTemplateInstantiations() const { return true; }

  static Key key(const NamedDecl *D) {
    return {D->getDeclContext()->getRedeclContext()->getPrimaryContext(), D->getDeclName()};
  }

  bool VisitFunctionDecl(FunctionDecl *FD) {
    if (const TemplateArgumentList *Args = FD->getTemplateSpecializationArgs()) {
      noteArgs(Args->asArray());
    }
    // Specializations of a template are the template's business (a
    // template of the name is noted below).
    if (isa<CXXMethodDecl>(FD) || isa<CXXDeductionGuideDecl>(FD) || FD->isLocalExternDecl() ||
        FD->isTemplated() || FD->getTemplateSpecializationKind() != TSK_Undeclared) {
      return true;
    }
    if (!FD->getDeclContext()->getRedeclContext()->isFileContext()) {
      return true;
    }
    Functions[key(FD)].insert(FD->getCanonicalDecl());
    return true;
  }

  bool VisitFunctionTemplateDecl(FunctionTemplateDecl *FTD) {
    if (FTD->getDeclContext()->getRedeclContext()->isFileContext()) {
      Templates.insert(key(FTD));
    }
    return true;
  }

  bool VisitClassTemplateSpecializationDecl(ClassTemplateSpecializationDecl *D) {
    noteArgs(D->getTemplateArgs().asArray());
    return true;
  }

  bool VisitVarTemplateSpecializationDecl(VarTemplateSpecializationDecl *D) {
    noteArgs(D->getTemplateArgs().asArray());
    return true;
  }

  bool VisitDeclRefExpr(DeclRefExpr *E) {
    Refs.push_back(E);
    return true;
  }

  bool VisitUnresolvedLookupExpr(UnresolvedLookupExpr *E) {
    Lookups.push_back(E);
    return true;
  }

  // The shadows of a using-declaration are not visited as declarations.
  bool VisitUsingDecl(UsingDecl *D) {
    for (const UsingShadowDecl *U : D->shadows()) {
      Shadows.push_back(U);
    }
    return true;
  }

private:
  void noteArgs(llvm::ArrayRef<TemplateArgument> Args) {
    for (const TemplateArgument &A : Args) {
      if (A.getKind() == TemplateArgument::Declaration) {
        TemplateArgs.insert(A.getAsDecl()->getCanonicalDecl());
      } else if (A.getKind() == TemplateArgument::Pack) {
        noteArgs(A.pack_elements());
      }
    }
  }
};

// The body mentions the name of the function it is in: __func__ and
// friends, or std::source_location (whose current() reads it through a
// default argument).
bool namesItself(const Stmt *S) {
  if (S == nullptr) {
    return false;
  }
  if (isa<PredefinedExpr, SourceLocExpr>(S)) {
    return true;
  }
  if (const auto *D = dyn_cast<CXXDefaultArgExpr>(S); D != nullptr && namesItself(D->getExpr())) {
    return true;
  }
  if (const auto *D = dyn_cast<CXXDefaultInitExpr>(S); D != nullptr && namesItself(D->getExpr())) {
    return true;
  }
  return std::ranges::any_of(S->children(), [](const Stmt *C) { return namesItself(C); });
}

std::optional<std::string> codeOf(QualType T);

std::optional<std::string> codeOfArg(const TemplateArgument &A) {
  switch (A.getKind()) {
  case TemplateArgument::Type:
    return codeOf(A.getAsType());
  case TemplateArgument::Integral: {
    llvm::SmallString<24> S;
    A.getAsIntegral().toString(S);
    std::string Out = S.str().str();
    if (!Out.empty() && Out[0] == '-') {
      Out[0] = 'm';
    }
    return Out;
  }
  default:
    return std::nullopt;
  }
}

std::optional<std::string> builtinCode(const BuiltinType *B, QualType Sugared) {
  switch (B->getKind()) {
  case BuiltinType::Bool:
    return "bool";
  case BuiltinType::Char_S:
  case BuiltinType::Char_U:
    return "char";
  case BuiltinType::SChar:
    return "i8";
  case BuiltinType::UChar:
    return "u8";
  case BuiltinType::Short:
    return "i16";
  case BuiltinType::UShort:
    return "u16";
  case BuiltinType::Int:
    return "i32";
  case BuiltinType::UInt:
    return "u32";
  case BuiltinType::Long:
    return "i64";
  case BuiltinType::ULong:
    return cxxr::namesSize(Sugared) ? "usize" : "u64";
  case BuiltinType::LongLong:
    return "ll";
  case BuiltinType::ULongLong:
    return "ull";
  case BuiltinType::Float:
    return "f32";
  case BuiltinType::Double:
    return "f64";
  case BuiltinType::LongDouble:
    return "f80";
  case BuiltinType::WChar_S:
  case BuiltinType::WChar_U:
    return "wchar";
  case BuiltinType::Char8:
    return "c8";
  case BuiltinType::Char16:
    return "c16";
  case BuiltinType::Char32:
    return "c32";
  default:
    return std::nullopt;
  }
}

// The code of a parameter type in the name scheme, or nullopt.
std::optional<std::string> codeOf(QualType T) {
  if (T.isNull() || T.isVolatileQualified()) {
    return std::nullopt;
  }
  if (const auto *RT = T->getAs<ReferenceType>()) {
    const QualType P = RT->getPointeeType();
    std::string Prefix = "rref_";
    if (isa<LValueReferenceType>(RT)) {
      Prefix = P.isConstQualified() ? "cref_" : "ref_";
    }
    const std::optional<std::string> C = codeOf(P.getUnqualifiedType());
    return C ? std::optional<std::string>(Prefix + *C) : std::nullopt;
  }
  if (const auto *PT = T->getAs<PointerType>()) {
    const QualType P = PT->getPointeeType();
    if (P->isFunctionType()) {
      return std::nullopt;
    }
    const std::optional<std::string> C = codeOf(P.getUnqualifiedType());
    return C ? std::optional<std::string>((P.isConstQualified() ? "cptr_" : "ptr_") + *C) : std::nullopt;
  }
  const QualType Canon = T.getCanonicalType().getUnqualifiedType();
  if (const auto *B = dyn_cast<BuiltinType>(Canon)) {
    return builtinCode(B, T);
  }
  if (const auto *ET = dyn_cast<EnumType>(Canon)) {
    const EnumDecl *ED = ET->getDecl();
    if (ED->getName().empty()) {
      return std::nullopt;
    }
    return ED->getName().str();
  }
  if (const auto *RT = dyn_cast<RecordType>(Canon)) {
    const RecordDecl *RD = RT->getDecl();
    if (RD->getName().empty()) {
      return std::nullopt;
    }
    const auto *Spec = dyn_cast<ClassTemplateSpecializationDecl>(RD);
    if (Spec == nullptr) {
      return RD->getName().str();
    }
    const llvm::StringRef N = Spec->getName();
    const TemplateArgumentList &Args = Spec->getTemplateArgs();
    if (Spec->isInStdNamespace() && (N == "basic_string" || N == "basic_string_view") && Args.size() > 0 &&
        Args[0].getKind() == TemplateArgument::Type &&
        Args[0].getAsType()->isSpecificBuiltinType(BuiltinType::Char_S)) {
      return N == "basic_string" ? "string" : "string_view";
    }
    std::string Out = N.str();
    // The standard containers' allocators and comparators are left out.
    unsigned Keep = Args.size();
    if (Spec->isInStdNamespace()) {
      if (N == "vector" || N == "optional" || N == "unique_ptr" || N == "shared_ptr" || N == "deque" ||
          N == "list" || N == "set" || N == "unordered_set" || N == "span") {
        Keep = 1;
      } else if (N == "array" || N == "pair" || N == "map" || N == "unordered_map") {
        Keep = 2;
      }
    }
    for (unsigned I = 0; I < Keep && I < Args.size(); ++I) {
      const std::optional<std::string> C = codeOfArg(Args[I]);
      if (!C) {
        return std::nullopt;
      }
      Out += "_" + *C;
    }
    return Out;
  }
  return std::nullopt;
}

class OverloadsPass {
public:
  OverloadsPass(cxxr::Session &S, const Collector &C) : S(S), C(C) {}

  void run() {
    for (const auto &[K, Members] : C.Functions) {
      if (Members.size() + (C.Templates.contains(K) ? 1 : 0) < 2 || !K.second.isIdentifier()) {
        continue;
      }
      if (std::ranges::none_of(Members, [&](const FunctionDecl *F) { return S.inMainFile(F); })) {
        continue;
      }
      group(K, Members);
    }
  }

private:
  cxxr::Session &S;
  const Collector &C;

  // The first declaration of the group in the translation unit.
  [[nodiscard]] const FunctionDecl *first(const std::set<const FunctionDecl *> &Members) const {
    const FunctionDecl *Best = nullptr;
    for (const FunctionDecl *M : Members) {
      for (const FunctionDecl *R : M->redecls()) {
        if (Best == nullptr || S.SM.isBeforeInTranslationUnit(R->getLocation(), Best->getLocation())) {
          Best = R;
        }
      }
    }
    return Best;
  }

  // Renames the group; false (with a finding) when it is refused.
  bool group(const Key &K, const std::set<const FunctionDecl *> &Members) {
    const FunctionDecl *First = first(Members);
    const std::string Name = K.second.getAsString();
    auto Refuse = [&](const std::string &Why) {
      S.finding(First->getLocation(), "overloads of '" + Name + "' kept: " + Why);
      return false;
    };
    if (C.Templates.contains(K)) {
      return Refuse("a function template of the same name competes");
    }
    // The new name of each member.
    std::map<const FunctionDecl *, std::string> NewName;
    std::set<std::string> Taken;
    for (const FunctionDecl *M : Members) {
      for (const FunctionDecl *R : M->redecls()) {
        if (!S.inMainFile(R)) {
          return Refuse("an overload is declared outside the main file");
        }
      }
      if (M->isMain()) {
        return Refuse("one of them is main");
      }
      if (M->isExternC()) {
        return Refuse("an overload has C language linkage");
      }
      if (M->isTemplated() || M->getTemplateSpecializationKind() != TSK_Undeclared) {
        return Refuse("an overload is a template specialization");
      }
      if (M->isExternallyVisible() && !S.Opts.WholeProgram) {
        return Refuse("an overload has external linkage and other translation units may call it by its name");
      }
      if (M->hasAttr<AsmLabelAttr>() || M->hasAttr<AliasAttr>()) {
        return Refuse("an overload has an assembler name");
      }
      const FunctionDecl *Def = M->getDefinition();
      if (Def != nullptr && namesItself(Def->getBody())) {
        return Refuse("an overload reads its own name (__func__ or std::source_location)");
      }
      if (C.TemplateArgs.contains(M)) {
        return Refuse("an overload is used as a template argument");
      }
      std::string New = Name;
      for (const ParmVarDecl *P : M->parameters()) {
        const std::optional<std::string> Code = codeOf(P->getType());
        if (!Code) {
          return Refuse("parameter type '" + P->getType().getAsString() + "' has no code in the name scheme");
        }
        New += "_" + *Code;
      }
      if (M->getNumParams() == 0) {
        New += "_void";
      }
      if (M->isVariadic()) {
        New += "_va";
      }
      if (!Taken.insert(New).second) {
        return Refuse("two overloads would both be named '" + New + "'");
      }
      if (S.Ctx.Idents.find(New) != S.Ctx.Idents.end()) {
        return Refuse("the name '" + New + "' is already used in the translation unit");
      }
      NewName[M] = New;
    }
    for (const UsingShadowDecl *U : C.Shadows) {
      if (const auto *F = dyn_cast<FunctionDecl>(U->getTargetDecl());
          F != nullptr && Members.contains(F->getCanonicalDecl())) {
        return Refuse("a using-declaration names it");
      }
    }
    const IdentifierInfo *II = K.second.getAsIdentifierInfo();
    for (const UnresolvedLookupExpr *E : C.Lookups) {
      for (const NamedDecl *D : E->decls()) {
        const auto *F = dyn_cast<FunctionDecl>(D->getUnderlyingDecl());
        if (F != nullptr && Members.contains(F->getCanonicalDecl())) {
          return Refuse("a call in a template depends on the template arguments");
        }
      }
      if (E->getName().getAsIdentifierInfo() == II && E->getQualifier() == nullptr &&
          !S.SM.isBeforeInTranslationUnit(E->getBeginLoc(), First->getLocation())) {
        return Refuse("a call in a template depends on the template arguments");
      }
    }
    // Each edit: the location of a name token and its new text.
    std::map<SourceLocation, std::string> Edits;
    for (const auto &[M, New] : NewName) {
      for (const FunctionDecl *R : M->redecls()) {
        Edits[R->getLocation()] = New;
      }
    }
    for (const DeclRefExpr *E : C.Refs) {
      const auto *F = dyn_cast<FunctionDecl>(E->getDecl());
      if (F == nullptr) {
        continue;
      }
      const auto It = NewName.find(F->getCanonicalDecl());
      if (It == NewName.end()) {
        if (E->getNameInfo().getName().getAsIdentifierInfo() == II && E->getQualifier() == nullptr &&
            !S.SM.isBeforeInTranslationUnit(E->getBeginLoc(), First->getLocation())) {
          const PresumedLoc P = S.SM.getPresumedLoc(S.SM.getExpansionLoc(E->getLocation()));
          return Refuse("a call of '" + Name + "' on line " + std::to_string(P.isValid() ? P.getLine() : 0) +
                        " resolves to another function");
        }
        continue;
      }
      Edits[E->getLocation()] = It->second;
    }
    for (const auto &[Loc, New] : Edits) {
      if (!S.inMainFile(Loc)) {
        return Refuse(Loc.isMacroID() ? "a reference is written in a macro" : "a header refers to it");
      }
      Token Tok;
      if (Lexer::getRawToken(Loc, Tok, S.SM, S.LO) || !Tok.is(tok::raw_identifier) ||
          Tok.getRawIdentifier() != Name) {
        return Refuse("a reference is not spelled '" + Name + "'");
      }
    }
    for (const auto &[Loc, New] : Edits) {
      S.replace(SourceRange(Loc, Loc), New);
    }
    return true;
  }
};

void run(cxxr::Session &S) {
  Collector C;
  C.TraverseDecl(S.Ctx.getTranslationUnitDecl());
  OverloadsPass P(S, C);
  P.run();
}

const cxxr::RegisterPass Reg("overloads", "overloaded free functions -> names derived from parameter types",
                             run);

} // namespace
