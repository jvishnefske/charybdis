// expect: R-CXX-OVERLOAD
// why: a default argument makes one function callable with two arities; Rust has no default arguments.
#include "charybdis.hpp"

std::int32_t scale(std::int32_t x, std::int32_t k = 2);

std::int32_t scale(std::int32_t x, std::int32_t k) {
  return cb::mul(x, k);
}

int main() {
  cb::println(scale(5));
  cb::println(scale(5, 3));
  return 0;
}
