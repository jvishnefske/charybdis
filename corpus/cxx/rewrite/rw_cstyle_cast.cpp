// Rewrite target: C-style and functional casts between integer types. The
// rewriter must turn each `(T)e` and `T(e)` into static_cast<T'>(e), where
// T' is the fixed-width type of T (unsigned char -> std::uint8_t, short ->
// std::int16_t, unsigned -> std::uint32_t, long -> std::int64_t), and the
// mixed int arithmetic into cb:: helpers on one type.
#include <cstdio>

int main() {
  int big = 300;
  unsigned char low = (unsigned char)big;
  printf("(unsigned char)300 = %d\n", (int)low);
  int neg = -1;
  unsigned as_unsigned = (unsigned)neg;
  printf("(unsigned)-1 = %u\n", as_unsigned);
  long wide = 70000;
  short narrow = (short)wide;
  printf("(short)70000 = %d\n", (int)narrow);
  long product = (long)big * (long)big * (long)big * 100;
  printf("product %ld\n", product);
  unsigned long ul = (unsigned long)(-2L);
  printf("(unsigned long)-2 = %lu\n", ul);
  int avg = (int)((long(big) + long(wide)) / 2);
  printf("avg %d\n", avg);
  int signed_back = (int)as_unsigned;
  printf("(int)%u = %d\n", as_unsigned, signed_back);
  return 0;
}
