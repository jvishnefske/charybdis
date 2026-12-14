#include <cstdio>

// Nested loops: each one is rewritten, inner ones inside outer ones.
const int N = 4;

int main() {
  int grid[N][N];
  for (int r = 0; r < N; ++r) {
    for (int c = 0; c < N; ++c) {
      grid[r][c] = r * N + c;
    }
  }
  // A triangle: the inner bound is the outer loop variable.
  int tri = 0;
  for (int r = 0; r < N; ++r)
    for (int c = 0; c <= r; ++c)
      tri += grid[r][c];
  // A counting loop inside a while form, with a continue in the outer one.
  int diag = 0;
  for (int d = N - 1; d >= 0; --d) {
    if (d == 2)
      continue;
    for (int k = 0; k < 2; ++k) {
      diag += grid[d][d] * (k + 1);
    }
  }
  std::printf("%d %d %d\n", grid[3][2], tri, diag);
  return 0;
}
