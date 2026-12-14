// expect: R-CORE-ALIAS
// why: two mutable references into the same vector in one call are two overlapping &mut borrows, which Rust rejects.
#include "charybdis.hpp"

void swap_values(std::int32_t& a, std::int32_t& b);

void swap_values(std::int32_t& a, std::int32_t& b) {
  const std::int32_t t = a;
  a = b;
  b = t;
}

int main() {
  std::vector<std::int32_t> v = std::vector<std::int32_t>{1, 2};
  swap_values(v[0], v[1]);
  cb::println(v[0]);
  cb::println(v[1]);
  return 0;
}
