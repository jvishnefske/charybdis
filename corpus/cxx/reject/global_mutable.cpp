// expect: R-CXX-GLOBAL
// why: a mutable global variable would be a Rust `static mut`, which needs unsafe.
#include "charybdis.hpp"

std::int32_t counter = 0;

void bump();

void bump() {
  counter = cb::add(counter, 1);
}

int main() {
  bump();
  bump();
  cb::println(counter);
  return 0;
}
