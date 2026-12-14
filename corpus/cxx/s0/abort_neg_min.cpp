#include "charybdis.hpp"

// Negating the minimum of a signed type aborts.

int main() {
  const std::int8_t a = std::int8_t{-127};
  cb::println(cb::neg(a));
  const std::int8_t b = cb::sub(a, std::int8_t{1});
  cb::println(b);
  cb::println(cb::neg(b));
  return 0;
}
