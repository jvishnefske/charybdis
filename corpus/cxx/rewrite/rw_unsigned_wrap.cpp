// Rewrite target: deliberate unsigned wrap-around. The rewriter must turn
// `+` and `*` on unsigned 32/64-bit operands whose overflow the original
// relies on into cb::wrapping_add / cb::wrapping_mul (Rust panics on a
// plain overflowing `+`), `^`, `>>`, `<<` into cb:: helpers, and the
// `const char*` loop into a loop over a std::string_view.
#include <cstdint>
#include <cstdio>

unsigned fnv1a(const char *s) {
  unsigned h = 2166136261u;
  for (int i = 0; s[i] != '\0'; i++) {
    h ^= (unsigned char)s[i];
    h *= 16777619u;
  }
  return h;
}

unsigned long xorshift(unsigned long x) {
  x ^= x << 13;
  x ^= x >> 7;
  x ^= x << 17;
  return x;
}

int main() {
  printf("fnv1a(\"\") = %u\n", fnv1a(""));
  printf("fnv1a(\"a\") = %u\n", fnv1a("a"));
  printf("fnv1a(\"charybdis\") = %u\n", fnv1a("charybdis"));
  unsigned long x = 88172645463325252UL;
  for (int i = 0; i < 4; i++) {
    x = xorshift(x);
    printf("xorshift %lu\n", x);
  }
  unsigned down = 3u;
  down = down - 5u;
  printf("3 - 5 = %u\n", down);
  unsigned long lcg = 1;
  for (int i = 0; i < 3; i++) {
    lcg = lcg * 6364136223846793005UL + 1442695040888963407UL;
    printf("lcg %lu\n", lcg);
  }
  return 0;
}
