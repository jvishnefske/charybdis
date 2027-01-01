// expect: R-CORE-ORDER
// why: two printing functions are arguments of one call, and C++ leaves their order unspecified where Rust goes left to right.
#include "charybdis.hpp"

std::int32_t f(std::int32_t x);

std::int32_t g(std::int32_t x);

std::int32_t f(std::int32_t x) {
  cb::println("f");
  return cb::add(x, 1);
}

std::int32_t g(std::int32_t x) {
  cb::println("g");
  return cb::mul(x, 2);
}

int main() {
  const std::int32_t r = cb::add(f(1), g(2));
  cb::println(r);
  return 0;
}
