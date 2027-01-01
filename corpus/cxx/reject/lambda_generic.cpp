// expect: R-CXX-LAMBDA
// why: a lambda with an `auto` parameter is generic, and a Rust closure cannot be generic.
#include "charybdis.hpp"

int main() {
  const std::int32_t k = 10;
  const auto f = [&](auto x) -> std::int32_t { return cb::add(x, k); };
  cb::println(f(5));
  return 0;
}
