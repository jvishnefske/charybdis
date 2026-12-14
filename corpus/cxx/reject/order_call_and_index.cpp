// expect: R-CORE-ORDER
// why: a printing call and an indexing that can abort are arguments of one call, so whether the print happens before an abort is unspecified in C++.
#include "charybdis.hpp"

std::int32_t f(std::int32_t x);

std::int32_t f(std::int32_t x) {
  cb::println("f");
  return cb::add(x, 1);
}

int main() {
  const std::vector<std::int32_t> v = std::vector<std::int32_t>{10, 20, 30};
  const std::int32_t r = cb::add(f(1), v[2]);
  cb::println(r);
  return 0;
}
