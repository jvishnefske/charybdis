// expect: R-CXX-CAST
// why: const_cast removes constness that the Rust image (a shared borrow) relies on.
#include "charybdis.hpp"

std::int32_t read(const std::int32_t& x);

std::int32_t read(const std::int32_t& x) {
  const std::int32_t y = const_cast<std::int32_t&>(x);
  return y;
}

int main() {
  const std::int32_t v = 9;
  cb::println(read(v));
  return 0;
}
