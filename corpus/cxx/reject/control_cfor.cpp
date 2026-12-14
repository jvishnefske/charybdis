// expect: R-CXX-CONTROL
// why: a C-style for loop is not in S; the subset writes `for (const T i : cb::range(a, b))` or a while loop.
#include "charybdis.hpp"

int main() {
  for (std::int32_t i = 0; i < 3; i = cb::add(i, 1)) {
    cb::println(i);
  }
  return 0;
}
