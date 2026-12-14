// expect: R-CXX-IMPLICIT-CONV
// why: an std::uint8_t argument is converted implicitly to an std::int32_t parameter; Rust would not compile the call.
#include "charybdis.hpp"

std::int32_t twice(std::int32_t a);

std::int32_t twice(std::int32_t a) {
  return cb::mul(a, 2);
}

int main() {
  const std::uint8_t b = std::uint8_t{9};
  cb::println(twice(b));
  return 0;
}
