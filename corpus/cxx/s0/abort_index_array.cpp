#include "charybdis.hpp"

// An out-of-bounds index into a std::array aborts (standard library
// hardening; Rust: "index out of bounds").

int main() {
  std::array<std::int32_t, 4> a = cb::array_repeat<std::int32_t, 4>(1);
  for (const std::size_t i : cb::range(0UZ, 10UZ)) {
    a[i] = cb::mul(a[i], 2);
    cb::println(i);
  }
  cb::println("not reached");
  return 0;
}
