// expect: R-CXX-POINTER
// why: pointer arithmetic on data() bypasses bounds checks; the subset indexes or slices with subspan.
#include "charybdis.hpp"

int main() {
  const std::array<std::int32_t, 3> a = std::array<std::int32_t, 3>{1, 2, 3};
  const std::int32_t* p = a.data();
  cb::println(*(p + 2));
  return 0;
}
