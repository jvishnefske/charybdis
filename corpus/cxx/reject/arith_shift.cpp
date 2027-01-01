// expect: R-CXX-ARITH
// why: a raw `<<` is undefined for a shift count at or above the width; the subset writes cb::shl.
#include "charybdis.hpp"

int main() {
  const std::uint32_t a = 5U;
  const std::uint32_t s = a << 2U;
  cb::println(s);
  return 0;
}
