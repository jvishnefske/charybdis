#include "charybdis.hpp"
#include <cstdio>

// cb::abort written by the program ends it like abort(): printf's buffered
// output would be lost, cb::print's not. Everything is kept.
std::int32_t parse_digit(char c) {
  if (c < '0' || c > '9') {
    printf("bad digit\n");
    cb::abort();
  }
  return c - '0';
}

int main() {
  printf("%d\n", parse_digit('7'));
  printf("%d\n", parse_digit('x'));
  return 0;
}
