// expect: R-CXX-IMPLICIT-CONV
// why: an std::int32_t variable initialises an std::int64_t implicitly; Rust converts nowhere implicitly, so the subset writes static_cast.
#include "charybdis.hpp"

int main() {
  const std::int32_t x = 7;
  const std::int64_t w = x;
  cb::println(w);
  return 0;
}
