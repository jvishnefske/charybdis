// expect: R-CXX-EXCEPTION
// why: a throw expression (here on a path not taken at run time) has no Rust image; errors are std::expected in S1.
#include "charybdis.hpp"

std::int32_t checked_div(std::int32_t a, std::int32_t b);

std::int32_t checked_div(std::int32_t a, std::int32_t b) {
  if (b == 0) {
    throw 1;
  }
  return cb::div(a, b);
}

int main() {
  cb::println(checked_div(42, 6));
  return 0;
}
