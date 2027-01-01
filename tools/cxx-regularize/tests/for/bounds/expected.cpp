#include "charybdis.hpp"
#include <cstdio>

// Counting loops the range form cannot prove: they become while loops.
int g_limit = 4;

void bump() { ++g_limit; }

int main() {
  // The bound has another type than the loop variable: with n above
  // INT_MAX this loop is defined and stops at the break, while
  // cb::range(0, static_cast<int>(n)) would be empty.
  long n = 1L << 40;
  {
    int i = 0;
    while (i < n) {
      if (i == 5) {
        break;
      }
      std::printf("%d ", i);
      ++i;
    }
  }
  std::printf("\n");
  // The bound changes in the body.
  int m = 6;
  {
    int i = 0;
    while (i < m) {
      m -= 1;
      std::printf("m%d ", m);
      ++i;
    }
  }
  std::printf("\n");
  // The body writes the loop variable.
  {
    int i = 0;
    while (i < 10) {
      i += 2;
      std::printf("i%d ", i);
      ++i;
    }
  }
  std::printf("\n");
  // A global bound a call may change.
  {
    int i = 0;
    while (i < g_limit) {
      if (i == 1) {
        bump();
      }
      std::printf("g%d ", i);
      ++i;
    }
  }
  std::printf("\n");
  // The bound's address escapes.
  int lim = 3;
  int *plim = &lim;
  {
    int i = 0;
    while (i < lim) {
      std::printf("p%d ", i + *plim);
      ++i;
    }
  }
  std::printf("\n");
  // A literal bound that compares in unsigned: -1 is UINT_MAX here, and
  // the range form spells that value.
  int seen = 0;
  for (const std::uint32_t u : cb::range(4294967290U, 4294967295U)) {
    ++seen;
  }
  // A lambda captures the loop variable by reference.
  int total = 0;
  {
    int i = 0;
    while (i < 4) {
      {
        auto add = [&] { total += i; };
        add();
      }
      ++i;
    }
  }
  // long long has no fixed-width spelling in the subset.
  long long big = 0;
  {
    long long q = 0;
    while (q < 3) {
      big += q;
      ++q;
    }
  }
  std::printf("seen=%d total=%d big=%lld\n", seen, total, big);
  return 0;
}
