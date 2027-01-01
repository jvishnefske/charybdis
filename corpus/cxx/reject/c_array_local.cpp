// expect: R-CXX-C-ARRAY
// why: a C array decays to a pointer and is not bounds-checked; the image of [T; N] is std::array.
#include "charybdis.hpp"

int main() {
  const std::int32_t a[3] = {4, 5, 6};
  cb::println(a[1]);
  return 0;
}
