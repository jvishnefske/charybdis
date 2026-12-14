// Rewrite target: C arrays. The rewriter must turn `int a[N]` into
// std::array<std::int32_t, N> (nested for the 2-D grid), the
// `sizeof a / sizeof a[0]` idiom into a.size(), the pointer+length
// parameter into std::span<const std::int32_t>, the C-style index loops
// into cb::range, `+=` and `*` into cb:: helpers, and printf into cb::print.
#include <cstdio>

int sum(const int a[], int n) {
  int s = 0;
  for (int i = 0; i < n; i++) {
    s += a[i];
  }
  return s;
}

int main() {
  int a[6] = {3, 1, 4, 1, 5, 9};
  int b[4] = {0};
  int n = (int)(sizeof a / sizeof a[0]);
  for (int i = 0; i < 4; i++) {
    b[i] = a[i] * a[i + 2];
  }
  printf("sum a = %d\n", sum(a, n));
  printf("sum b = %d\n", sum(b, 4));
  int grid[3][3] = {{1, 2, 3}, {4, 5, 6}, {7, 8, 9}};
  int diag = 0;
  for (int i = 0; i < 3; i++) {
    diag += grid[i][i];
  }
  printf("diag = %d\n", diag);
  return 0;
}
