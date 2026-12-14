#include <cstdio>

// Arrays filled by loops before they are read.
struct Pixel {
  int r;
  int g;
  int b;
};

enum Dir { North, East, South, West };

int main() {
  int squares[8]{};
  for (int i = 0; i < 8; ++i) {
    squares[i] = i * i;
  }
  int grid[3][4]{};
  for (int r = 0; r < 3; ++r) {
    for (int c = 0; c < 4; ++c) {
      grid[r][c] = r * 10 + c;
    }
  }
  Pixel row[2]{};
  for (int i = 0; i < 2; ++i) {
    row[i].r = i;
    row[i].g = 2 * i;
    row[i].b = 3 * i;
  }
  const char *names[3]{};
  names[0] = "a";
  names[1] = "b";
  names[2] = "c";
  Dir path[4]{};
  path[0] = North;
  path[1] = East;
  path[2] = South;
  path[3] = West;
  int total = 0;
  for (int i = 0; i < 8; ++i) {
    total += squares[i];
  }
  std::printf("%d %d %d %s%s%s %d\n", total, grid[2][3], row[1].b, names[0], names[1], names[2],
              static_cast<int>(path[3]));
  return 0;
}
