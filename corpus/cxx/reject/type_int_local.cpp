// expect: R-CXX-TYPE
// why: `int` is allowed only as the return type of main; a local of type int has a platform-chosen width.
#include "charybdis.hpp"

std::int32_t twice(std::int32_t a);

std::int32_t twice(std::int32_t a) {
  const int r = cb::mul(a, 2);
  return r;
}

int main() {
  cb::println(twice(21));
  return 0;
}
