// expect: R-CXX-CAST
// why: a C-style cast may be a static, const or reinterpret cast depending on the types; the subset spells static_cast.
#include "charybdis.hpp"

int main() {
  const std::int32_t x = -3;
  const std::int64_t w = (std::int64_t)x;
  cb::println(w);
  return 0;
}
