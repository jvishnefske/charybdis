#include "charybdis.hpp"

// value() of an empty std::optional aborts (Rust: unwrap on None).

std::optional<std::uint32_t> lookup(std::uint32_t key);

std::optional<std::uint32_t> lookup(std::uint32_t key) {
  if (key < 3U) {
    return std::make_optional(cb::mul(key, 100U));
  }
  return std::nullopt;
}

int main() {
  for (const std::uint32_t k : cb::range(0U, 5U)) {
    const std::optional<std::uint32_t> v = lookup(k);
    cb::println(v.value());
  }
  return 0;
}
