#include <cstdio>
#include <vector>

// ++, -- and compound assignments whose value is discarded.
struct Account {
  long balance;
  int ops;
};

void deposit(Account &a, long amount) {
  a.balance = a.balance + amount;
  a.ops = a.ops + 1;
}

int main() {
  int i = 0;
  i = i + 1;
  i = i + 1;
  i = i - 1;
  i = i - 1;
  i = i + 10;
  i = i - 3;
  i = i * -4;
  i = i / 3;
  i = i % 5;
  std::printf("i=%d\n", i);
  // Narrow and unsigned types: both spellings promote and convert back.
  short s = 32000;
  s = s + 700;
  unsigned char c = 250;
  c = c + 10;
  unsigned u = 0;
  u = u - 1;
  unsigned bits = 0xF0;
  bits = bits << 2;
  bits = bits >> 1;
  bits = bits & 0x1F8;
  bits = bits | 1;
  bits = bits ^ 0x100;
  std::printf("s=%d c=%d u=%u bits=%u\n", s, c, u, bits);
  // Floating point.
  double d = 1.5;
  d = d * 4;
  d = d - 0.25;
  d = d + 1;
  std::printf("d=%.2f\n", d);
  // Members, array and vector elements, an operand needing parentheses.
  Account acc{100, 0};
  deposit(acc, 50);
  acc.balance = acc.balance - (30 + 5);
  int hist[4] = {0, 0, 0, 0};
  std::vector<int> counts(4);
  for (int k = 0; k < 10; k = k + 1) {
    hist[k % 4] = hist[k % 4] + 1;
    counts[k % 4] = counts[k % 4] + k;
  }
  std::printf("%ld %d %d %d %d %d\n", acc.balance, acc.ops, hist[0], hist[3], counts[1], counts[2]);
  // A comma statement, and the steps of a loop.
  int lo = 0, hi = 9;
  lo = lo + 1, hi = hi - 1;
  for (int a = 0, b = 8; a < b; a = a + 1, b = b - 2) {
    std::printf("(%d,%d)", a, b);
  }
  std::printf(" lo=%d hi=%d\n", lo, hi);
  return 0;
}
