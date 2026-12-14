// expect: R-CXX-POINTER
// why: a raw pointer parameter (and the `&x` that feeds it) has no safe Rust image without ownership facts.
#include "charybdis.hpp"

void set_five(std::int32_t* p);

void set_five(std::int32_t* p) {
  *p = 5;
}

int main() {
  std::int32_t x = 0;
  set_five(&x);
  cb::println(x);
  return 0;
}
