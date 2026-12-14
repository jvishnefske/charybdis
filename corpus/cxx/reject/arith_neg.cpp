// expect: R-CXX-ARITH
// why: a raw unary minus on a variable is undefined for the minimum value; the subset writes cb::neg.
#include "charybdis.hpp"

int main() {
  const std::int32_t x = 17;
  const std::int32_t n = -x;
  cb::println(n);
  return 0;
}
