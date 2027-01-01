// expect: R-CXX-TYPE
// why: `long` is 32 bits on some platforms and 64 on others; the subset spells it std::int64_t.
#include "charybdis.hpp"

int main() {
  const long big = 5000000000L;
  cb::println(cb::mul(big, 2L));
  return 0;
}
