#include "charybdis.hpp"

// Overflow of a narrow type aborts even though plain C++ would compute the
// product in int without overflow: cb::mul computes in std::uint8_t.

int main() {
  std::uint8_t x = std::uint8_t{3};
  for (const std::int32_t i : cb::range(0, 10)) {
    cb::print(i);
    cb::print(": ");
    cb::println(x);
    x = cb::mul(x, std::uint8_t{3});
  }
  cb::println("not reached");
  return 0;
}
