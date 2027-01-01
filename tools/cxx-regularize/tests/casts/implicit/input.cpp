#include <cstdio>
#include <vector>

// Implicit conversions on initialisation, assignment, return and argument
// passing, including the narrowing ones C++ defines modulo 2^N.
short clamp16(long v) {
  if (v > 32767) {
    return 32767;
  }
  if (v < -32768) {
    return -32768;
  }
  return v;
}

unsigned char byte_of(int v) { return v; }

long sum(const std::vector<int> &xs) {
  long s = 0;
  for (int i = 0; i < 3; i = i + 1) {
    s = s + xs[i];
  }
  return s;
}

int main() {
  std::vector<int> xs = {100000, -5, 7};
  long total = sum(xs);
  int narrowed = 5000000000L;
  unsigned from_negative = -2;
  int from_unsigned = 4294967295u;
  unsigned char c = 300;
  std::printf("%ld %d %u %d %d\n", total, narrowed, from_negative, from_unsigned, c);
  std::printf("%d %d %d\n", clamp16(100000), clamp16(-7), byte_of(-1));
  return 0;
}
