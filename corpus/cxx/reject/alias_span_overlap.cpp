// expect: R-CORE-ALIAS
// why: the same vector is passed as a mutable span and a shared span in one call, a &mut borrow overlapping a & borrow.
#include "charybdis.hpp"

void add_into(std::span<std::int32_t> dst, std::span<const std::int32_t> src);

void add_into(std::span<std::int32_t> dst, std::span<const std::int32_t> src) {
  for (const std::size_t i : cb::range(0UZ, dst.size())) {
    dst[i] = cb::add(dst[i], src[i]);
  }
}

int main() {
  std::vector<std::int32_t> v = std::vector<std::int32_t>{1, 2, 3};
  add_into(v, v);
  for (const std::int32_t x : v) {
    cb::println(x);
  }
  return 0;
}
