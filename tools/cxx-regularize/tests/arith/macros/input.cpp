#include <climits>
#include <cstdio>

#define WIDTH 16
#define HEIGHT 9
#define AREA (WIDTH * HEIGHT)
#define MASK (~0u >> 4)
#define HALF(x) ((x) / 2)

// Macros: a whole constant expansion with arithmetic inside becomes its
// value; arithmetic on macro arguments is reported and kept.
int main() {
  int cells = AREA + 1;
  unsigned mask = MASK;
  int below = INT_MIN + 10;
  int half = HALF(cells);
  std::printf("%d %u %d %d %d\n", cells, mask, below, half, WIDTH * 2);
  return 0;
}
