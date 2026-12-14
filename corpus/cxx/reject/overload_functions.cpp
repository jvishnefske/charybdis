// expect: R-CXX-OVERLOAD
// why: two functions share a name and differ by parameter type; Rust has no overloading.
#include "charybdis.hpp"

std::int32_t twice(std::int32_t x);

std::int64_t twice(std::int64_t x);

std::int32_t twice(std::int32_t x) {
  return cb::mul(x, 2);
}

std::int64_t twice(std::int64_t x) {
  return cb::mul(x, 2L);
}

int main() {
  cb::println(twice(21));
  cb::println(twice(3000000000L));
  return 0;
}
