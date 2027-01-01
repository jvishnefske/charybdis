// expect: R-CXX-SIDE-EFFECT
// why: `i++` is a side effect inside an expression; the subset writes `i = cb::add(i, 1);`.
#include "charybdis.hpp"

int main() {
  std::int32_t i = 0;
  while (i < 3) {
    cb::println(i);
    i++;
  }
  return 0;
}
