#include "charybdis.hpp"
#include <cstdio>

enum Color { Red, Green, Blue };

// C-style and functional casts between arithmetic and enumeration types are
// static_casts; (void) discards.
int main() {
  int big = 70000;
  short wrapped = static_cast<short>(big);
  unsigned char low = static_cast<unsigned char>(big + 300);
  long widened = static_cast<long>(big) * 100000;
  int truncated = static_cast<int>(3.9);
  int fromEnum = static_cast<int>(Blue);
  Color c = static_cast<Color>(1);
  unsigned u = static_cast<unsigned>(-1);
  static_cast<void>(widened);
  std::printf("%d %d %ld %d %d %d %u\n", static_cast<std::int32_t>(wrapped), static_cast<int>(low), widened, truncated, fromEnum, static_cast<int>(c), u);
  return static_cast<int>(u % 5);
}
