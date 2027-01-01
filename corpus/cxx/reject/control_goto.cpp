// expect: R-CXX-CONTROL
// why: goto and labels are control flow that R has no spelling for.
#include "charybdis.hpp"

std::int32_t sum_to(std::int32_t n);

std::int32_t sum_to(std::int32_t n) {
  std::int32_t i = 0;
  std::int32_t s = 0;
again:
  if (i < n) {
    i = cb::add(i, 1);
    s = cb::add(s, i);
    goto again;
  }
  return s;
}

int main() {
  cb::println(sum_to(10));
  return 0;
}
