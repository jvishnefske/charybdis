// expect: R-CXX-TYPE
// why: floating point is not in S0 or S1 (float-to-int conversion and printing differ between C++ and Rust).
#include "charybdis.hpp"

int main() {
  const double d = 2.5;
  cb::println(static_cast<std::int32_t>(d));
  return 0;
}
