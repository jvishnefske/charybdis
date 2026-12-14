// expect: R-CXX-CAST
// why: reinterpret_cast reads an object's bytes as another type; it has no defined image in safe Rust.
#include "charybdis.hpp"

int main() {
  const std::int32_t x = -1;
  const std::uint32_t u = reinterpret_cast<const std::uint32_t&>(x);
  cb::println(u);
  return 0;
}
