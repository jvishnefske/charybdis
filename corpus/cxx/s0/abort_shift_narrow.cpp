#include "charybdis.hpp"

// The width that limits a shift is the operand type's, not int's: shifting
// a std::uint8_t by 8 aborts, where plain C++ would promote and give 256.

int main() {
  const std::uint8_t one = std::uint8_t{1};
  cb::println(cb::shl(one, 7));
  cb::println(cb::shr(one, 7));
  cb::println(cb::shl(one, 8));
  return 0;
}
