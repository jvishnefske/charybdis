// Spelling a type at a given point of the main file, for the passes that
// replace a type written one way (`auto`, an alias) by the spelling of the
// type itself (auto.cpp, aliases.cpp).
//
// cxxr::spellType gives the name of a type as written at namespace scope,
// or plain for a function-local type. That text denotes the same type at a
// use only when (1) every type it names is declared before the use and
// accessible there, (2) a function-local type is used inside its function,
// and (3) no declaration of the main file, and no namespace a using-
// directive nominates, gives the leading name of the spelling another
// meaning. TypeSpeller checks the three and refuses anything else.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#pragma once

#include "common.hpp"

#include <map>
#include <optional>
#include <set>
#include <string>
#include <vector>

namespace cxxr {

class TypeSpeller {
public:
  explicit TypeSpeller(Session &S);

  // The spelling of T valid at Use, or nullopt with the reason in Why.
  std::optional<std::string> spell(clang::QualType T, clang::SourceLocation Use, std::string &Why) const;

private:
  Session &S;
  // Declarations of the main file by name.
  std::map<std::string, std::vector<const clang::NamedDecl *>> Names;
  // Namespaces nominated by using-directives at file scope or in the main file.
  std::vector<const clang::NamespaceDecl *> Nominated;

  [[nodiscard]] bool sameEntity(const clang::NamedDecl *D, const clang::Decl *Want) const;
  [[nodiscard]] bool nameIsFree(const std::string &Name, const clang::Decl *Want) const;
  [[nodiscard]] bool usableAt(const clang::TagDecl *D, clang::SourceLocation Use, std::string &Why) const;
};

} // namespace cxxr
