// expect: R-CXX-MIXED
// why: comparing an std::int32_t with an std::uint32_t converts -1 to a huge unsigned value; Rust does not compile it.
#include "charybdis.hpp"

int main() {
  const std::int32_t a = -1;
  const std::uint32_t b = 1U;
  if (a < b) {
    cb::println("less");
  } else {
    cb::println("not less");
  }
  return 0;
}
