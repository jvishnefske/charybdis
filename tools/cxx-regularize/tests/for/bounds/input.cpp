#include <cstdio>

// Counting loops the range form cannot prove: they become while loops.
int g_limit = 4;

void bump() { ++g_limit; }

int main() {
  // The bound has another type than the loop variable: with n above
  // INT_MAX this loop is defined and stops at the break, while
  // cb::range(0, static_cast<int>(n)) would be empty.
  long n = 1L << 40;
  for (int i = 0; i < n; ++i) {
    if (i == 5) {
      break;
    }
    std::printf("%d ", i);
  }
  std::printf("\n");
  // The bound changes in the body.
  int m = 6;
  for (int i = 0; i < m; ++i) {
    m -= 1;
    std::printf("m%d ", m);
  }
  std::printf("\n");
  // The body writes the loop variable.
  for (int i = 0; i < 10; ++i) {
    i += 2;
    std::printf("i%d ", i);
  }
  std::printf("\n");
  // A global bound a call may change.
  for (int i = 0; i < g_limit; ++i) {
    if (i == 1) {
      bump();
    }
    std::printf("g%d ", i);
  }
  std::printf("\n");
  // The bound's address escapes.
  int lim = 3;
  int *plim = &lim;
  for (int i = 0; i < lim; ++i) {
    std::printf("p%d ", i + *plim);
  }
  std::printf("\n");
  // A literal bound that compares in unsigned: -1 is UINT_MAX here, and
  // the range form spells that value.
  int seen = 0;
  for (unsigned u = 4294967290U; u < -1; ++u) {
    ++seen;
  }
  // A lambda captures the loop variable by reference.
  int total = 0;
  for (int i = 0; i < 4; ++i) {
    auto add = [&] { total += i; };
    add();
  }
  // long long has no fixed-width spelling in the subset.
  long long big = 0;
  for (long long q = 0; q < 3; ++q) {
    big += q;
  }
  std::printf("seen=%d total=%d big=%lld\n", seen, total, big);
  return 0;
}
