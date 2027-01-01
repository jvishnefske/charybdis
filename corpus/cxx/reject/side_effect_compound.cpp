// expect: R-CXX-SIDE-EFFECT
// why: compound assignment `s += x` is not in S; the subset writes `s = cb::add(s, x);`.
#include "charybdis.hpp"

int main() {
  const std::vector<std::int32_t> v = std::vector<std::int32_t>{1, 2, 3};
  std::int32_t s = 0;
  for (const std::int32_t x : v) {
    s += x;
  }
  cb::println(s);
  return 0;
}
