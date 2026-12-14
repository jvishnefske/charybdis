#include <cstdio>
#include <cstring>

// What the pass leaves alone.
int total(const int *p, int n) {
  int s = 0;
  for (int i = 0; i < n; ++i) {
    s += p[i];
  }
  return s;
}

union Bits {
  int words[2];
  long whole;
};

int main() {
  // Decays to a pointer parameter.
  int a[3] = {1, 2, 3};
  int t = total(a, 3);
  // A string literal initializer.
  char name[8] = "abc";
  // Multi-dimensional.
  int grid[2][2] = {{1, 2}, {3, 4}};
  // Pointer arithmetic.
  int b[4] = {4, 5, 6, 7};
  int *end = b + 4;
  // The address of an element with a variable index.
  int c[2] = {8, 9};
  int k = 1;
  int *pc = &c[k];
  // Two declarators in one declaration.
  int d[2] = {1, 1}, e[2] = {2, 2};
  // Passed to a C library function.
  char buf[16];
  std::memset(buf, 0, sizeof buf);
  Bits u;
  u.whole = 0;
  std::printf("%d %s %d %d %d %d %d %d\n", t, name, grid[1][0], static_cast<int>(end - b), *pc, d[0], e[1], u.words[0] + buf[0]);
  return 0;
}
