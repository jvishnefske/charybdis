// Rewrite target: implicit integer conversions. The rewriter must make
// every non-literal implicit conversion explicit: narrowing ones become
// static_cast (modulo 2^N, as the original computes), widening ones
// static_cast too, and the integer promotions of narrow operands become
// arithmetic in one fixed-width type via cb:: helpers.
#include <cstdio>

short half(int x) { return x / 2; }

long widen_sum(int a, int b) {
  long r = a;
  r = r + b;
  return r;
}

int main() {
  int i = 1000;
  unsigned char c = i;
  printf("char from 1000: %d\n", c);
  short s = half(65000);
  printf("half(65000) = %d\n", s);
  long l = widen_sum(2000000000, 2000000000);
  printf("widen_sum = %ld\n", l);
  int back = l;
  printf("back to int = %d\n", back);
  unsigned char x = 200;
  unsigned char y = 100;
  int promoted = x + y;
  unsigned char wrapped = x + y;
  printf("promoted %d wrapped %d\n", promoted, wrapped);
  unsigned u = -5;
  printf("unsigned from -5: %u\n", u);
  long long_from_unsigned = u;
  printf("long from unsigned: %ld\n", long_from_unsigned);
  return 0;
}
