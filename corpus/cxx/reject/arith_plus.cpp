// expect: R-CXX-ARITH
// why: a raw `+` on signed integers is undefined on overflow; the subset writes cb::add, which aborts where Rust panics.
#include "charybdis.hpp"

int main() {
  const std::int32_t a = 40;
  const std::int32_t b = 2;
  const std::int32_t c = a + b;
  cb::println(c);
  return 0;
}
