// expect: R-CXX-NORETURN
// why: a non-void function can flow off its end (undefined in C++, a compile error in Rust), although no run takes that path.
#include "charybdis.hpp"

std::int32_t sign(std::int32_t x);

std::int32_t sign(std::int32_t x) {
  if (x > 0) {
    return 1;
  }
  if (x < 0) {
    return -1;
  }
  if (x == 0) {
    return 0;
  }
}

int main() {
  cb::println(sign(-4));
  cb::println(sign(0));
  cb::println(sign(9));
  return 0;
}
