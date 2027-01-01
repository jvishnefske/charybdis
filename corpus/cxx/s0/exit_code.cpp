#include "charybdis.hpp"

// main's return value is the process exit code (here 42, computed), and a
// by-value parameter that the function mutates.

std::int32_t digit_sum(std::int32_t n);

std::int32_t digit_sum(std::int32_t n) {
  std::int32_t s = 0;
  while (n > 0) {
    s = cb::add(s, cb::rem(n, 10));
    n = cb::div(n, 10);
  }
  return s;
}

int main() {
  const std::int32_t a = digit_sum(987654);
  cb::println(a);
  const std::int32_t code = cb::add(a, 3);
  cb::print("exiting with ");
  cb::println(code);
  return code;
}
