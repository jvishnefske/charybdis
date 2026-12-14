// expect: R-CXX-CONTROL
// why: do/while is not in S yet (roadmap); the subset writes `while (true)` with a break.
#include "charybdis.hpp"

int main() {
  std::int32_t i = 0;
  do {
    cb::println(i);
    i = cb::add(i, 1);
  } while (i < 3);
  return 0;
}
