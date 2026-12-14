#include <cstdio>

// Arguments made explicit keep overload resolution: the chosen overload's
// parameter receives an exact match.
long pick(long v) { return v * 10; }
int pick(int v) { return v + 1; }

unsigned mix(unsigned a, unsigned short b) { return a * 65536u + b; }

int main() {
  short s = 4;
  char c = 'a';
  long l = 7;
  std::printf("%d %d %ld\n", pick(s), pick(c), pick(l));
  std::printf("%u\n", mix(-1, 70000));
  bool flag = true;
  std::printf("%d\n", pick(flag));
  return 0;
}
