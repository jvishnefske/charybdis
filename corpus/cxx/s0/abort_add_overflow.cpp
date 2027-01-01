#include "charybdis.hpp"

// Signed overflow through cb::add aborts (Rust: "attempt to add with
// overflow", a panic, SIGABRT under panic = "abort"). The output before the
// abort is flushed.

int main() {
  std::int32_t x = 2147483600;
  for (const std::int32_t i : cb::range(0, 100)) {
    x = cb::add(x, 1);
    if (cb::rem(i, 10) == 0) {
      cb::println(x);
    }
  }
  cb::println("not reached");
  return 0;
}
