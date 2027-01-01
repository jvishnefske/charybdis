#include <cstdio>

enum Color { Red, Green, Blue };

// C-style and functional casts between arithmetic and enumeration types are
// static_casts; (void) discards.
int main() {
  int big = 70000;
  short wrapped = (short)big;
  unsigned char low = (unsigned char)(big + 300);
  long widened = long(big) * 100000;
  int truncated = (int)3.9;
  int fromEnum = (int)Blue;
  Color c = (Color)1;
  unsigned u = unsigned(-1);
  (void)widened;
  std::printf("%d %d %ld %d %d %d %u\n", wrapped, (int)low, widened, truncated, fromEnum, (int)c, u);
  return (int)(u % 5);
}
