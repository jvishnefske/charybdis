// expect: R-CXX-UNION
// why: a bit-field has an implementation-defined layout and no Rust image.
#include "charybdis.hpp"

struct Flags {
  std::uint32_t lo : 4;
  std::uint32_t hi : 4;
};

int main() {
  const Flags f = Flags{.lo = 3U, .hi = 9U};
  const std::uint32_t lo = f.lo;
  const std::uint32_t hi = f.hi;
  cb::println(lo);
  cb::println(hi);
  return 0;
}
