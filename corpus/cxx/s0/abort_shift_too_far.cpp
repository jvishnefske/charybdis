#include "charybdis.hpp"

// A shift by the width of the type or more aborts (undefined in plain C++).

int main() {
  for (const std::uint32_t s : cb::range(28U, 40U)) {
    cb::println(cb::shl(1U, s));
  }
  return 0;
}
