// expect: R-CXX-EXCEPTION
// why: a try/catch block has no Rust image; Rust has no exceptions to catch.
#include "charybdis.hpp"

int main() {
  std::int32_t r = 0;
  try {
    r = cb::add(r, 5);
  } catch (...) {
    r = 1;
  }
  cb::println(r);
  return 0;
}
