// Rewrite target: compound assignment and increments as statements. The
// rewriter must turn `x += e`, `-=`, `*=`, `/=`, `%=`, `<<=`, `>>=`, `&=`,
// `|=`, `^=` into `x = cb::op(x, e);`, `i++` / `++i` / `--i` statements
// into `i = cb::add(i, 1);` / cb::sub, and the C-style loop into a while
// or cb::range loop. Exit code 7.
#include <cstdio>

int main() {
  int x = 10;
  x += 5;
  printf("+= %d\n", x);
  x -= 3;
  printf("-= %d\n", x);
  x *= 4;
  printf("*= %d\n", x);
  x /= 5;
  printf("/= %d\n", x);
  x %= 7;
  printf("%%= %d\n", x);
  unsigned m = 1u;
  m <<= 10;
  printf("<<= %u\n", m);
  m >>= 3;
  printf(">>= %u\n", m);
  m |= 0x5u;
  printf("|= %u\n", m);
  m &= 0xFCu;
  printf("&= %u\n", m);
  m ^= 0xFFu;
  printf("^= %u\n", m);
  int count = 0;
  int i = 0;
  while (i < 10) {
    if (i % 3 == 0) {
      ++count;
    }
    i++;
  }
  printf("multiples of 3 below 10: %d\n", count);
  int down = 5;
  --down;
  down--;
  printf("down %d\n", down);
  long acc = 1;
  for (int k = 1; k <= 15; k += 2) {
    acc *= k;
  }
  printf("odd product %ld\n", acc);
  return 7;
}
