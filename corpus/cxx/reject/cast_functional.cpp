// expect: R-CXX-CAST
// why: a functional-notation cast `T(e)` is a C-style cast in disguise; the subset spells static_cast.
#include "charybdis.hpp"

int main() {
  const std::int64_t big = 300L;
  const std::uint8_t low = std::uint8_t(big);
  cb::println(low);
  return 0;
}
