#include "charybdis.hpp"
#include <cstdio>

// Nested loops: each one is rewritten, inner ones inside outer ones.
const int N = 4;

int main() {
  int grid[N][N];
  for (const std::int32_t r : cb::range(0, N)) {
    for (const std::int32_t c : cb::range(0, N)) {
      grid[r][c] = r * N + c;
    }
  }
  // A triangle: the inner bound is the outer loop variable.
  int tri = 0;
  for (const std::int32_t r : cb::range(0, N))
    {
      int c = 0;
      while (c <= r) {
        tri += grid[r][c];
        ++c;
      }
    }
  // A counting loop inside a while form, with a continue in the outer one.
  int diag = 0;
  {
    int d = N - 1;
    while (d >= 0) {
      if (d == 2)
        { --d; continue; }
      for (const std::int32_t k : cb::range(0, 2)) {
        diag += grid[d][d] * (k + 1);
      }
      --d;
    }
  }
  std::printf("%d %d %d\n", grid[3][2], tri, diag);
  return 0;
}
