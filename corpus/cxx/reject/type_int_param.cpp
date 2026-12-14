// expect: R-CXX-TYPE
// why: a parameter of type `int` has a platform-chosen width; the subset spells it std::int32_t.
#include "charybdis.hpp"

std::int32_t square(int a);

std::int32_t square(int a) {
  return cb::mul(a, a);
}

int main() {
  cb::println(square(12));
  return 0;
}
