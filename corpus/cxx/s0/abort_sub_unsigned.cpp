#include "charybdis.hpp"

// Unsigned subtraction below zero aborts (plain C++ would wrap).

int main() {
  std::size_t n = 3UZ;
  for (const std::int32_t i : cb::range(0, 10)) {
    cb::print(i);
    cb::print(": ");
    cb::println(n);
    n = cb::sub(n, 1UZ);
  }
  cb::println("not reached");
  return 0;
}
