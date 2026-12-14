#include "charybdis.hpp"
#include <cstdio>

// FNV-1a over a string (unsigned arithmetic wraps by design) and a
// polynomial rolling sum in signed arithmetic that stays in range.
unsigned fnv1a(const char *s) {
  unsigned h = 2166136261u;
  for (int i = 0; static_cast<std::int32_t>(s[i]) != 0; i = cb::add(i, 1)) {
    h = cb::wrapping_mul(cb::bit_xor(h, static_cast<std::uint32_t>(static_cast<unsigned char>(s[i]))), 16777619u);
  }
  return h;
}

long rolling(const int *v, int n) {
  long acc = 0;
  for (int i = 0; i < n; i = cb::add(i, 1)) {
    acc = cb::sub(cb::add(cb::mul(acc, 31L), static_cast<std::int64_t>(v[i])), 7L);
  }
  return acc;
}

int main() {
  int values[6] = {3, -1, 4, -1, 5, -9};
  std::printf("%u\n", fnv1a("hello"));
  std::printf("%u\n", fnv1a(""));
  std::printf("%ld\n", rolling(values, 6));
  std::printf("%ld\n", rolling(values, 0));
  return cb::rem(fnv1a("x"), 7U);
}
