#include "charybdis.hpp"
#include <cstdio>

// Arguments made explicit keep overload resolution: the chosen overload's
// parameter receives an exact match.
long pick(long v) { return v * 10; }
int pick(int v) { return v + 1; }

unsigned mix(unsigned a, unsigned short b) { return a * 65536u + static_cast<std::uint32_t>(b); }

int main() {
  short s = 4;
  char c = 'a';
  long l = 7;
  std::printf("%d %d %ld\n", pick(static_cast<std::int32_t>(s)), pick(static_cast<std::int32_t>(c)), pick(l));
  std::printf("%u\n", mix(static_cast<std::uint32_t>(-1), static_cast<std::uint16_t>(70000)));
  bool flag = true;
  std::printf("%d\n", pick(static_cast<std::int32_t>(flag)));
  return 0;
}
