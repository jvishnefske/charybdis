// expect: R-CXX-CONTROL
// why: a switch arm that falls through into the next one has no match equivalent in Rust.
#include "charybdis.hpp"

std::int32_t points(std::int32_t grade);

std::int32_t points(std::int32_t grade) {
  std::int32_t p = 0;
  switch (grade) {
    case 2: {
      p = cb::add(p, 10);
    }
    case 1: {
      p = cb::add(p, 5);
      break;
    }
    default: {
      break;
    }
  }
  return p;
}

int main() {
  cb::println(points(2));
  cb::println(points(1));
  cb::println(points(0));
  return 0;
}
