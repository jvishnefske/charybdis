#include "charybdis.hpp"

// A generic function aborts on overflow at the type it is instantiated
// with: the same template is fine at std::int64_t and aborts at std::int8_t.

template <cb::Integer T> T triangle(T n);

template <cb::Integer T> T triangle(T n) {
  T s = cb::sub(n, n);
  T i = s;
  while (i < n) {
    i = cb::add(i, cb::div(n, n));
    s = cb::add(s, i);
  }
  return s;
}

int main() {
  cb::println(triangle(100L));
  cb::println(triangle(std::int8_t{15}));
  cb::println(triangle(std::int8_t{16}));
  return 0;
}
