// expect: R-CXX-UNION
// why: a union overlays its members and has no safe Rust image; the subset (S1) uses std::variant.
#include "charybdis.hpp"

union Bits {
  std::int32_t i;
  std::uint32_t u;
};

int main() {
  const Bits b = Bits{.i = 5};
  cb::println(b.i);
  return 0;
}
