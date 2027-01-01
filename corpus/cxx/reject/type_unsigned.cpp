// expect: R-CXX-TYPE
// why: `unsigned` has a platform-chosen width; the subset spells it std::uint32_t.
#include "charybdis.hpp"

int main() {
  const unsigned n = 7U;
  cb::println(cb::mul(n, 6U));
  return 0;
}
