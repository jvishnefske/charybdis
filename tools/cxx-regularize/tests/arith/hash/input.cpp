#include <cstdio>

// FNV-1a over a string (unsigned arithmetic wraps by design) and a
// polynomial rolling sum in signed arithmetic that stays in range.
unsigned fnv1a(const char *s) {
  unsigned h = 2166136261u;
  for (int i = 0; s[i] != 0; i = i + 1) {
    h = (h ^ static_cast<unsigned char>(s[i])) * 16777619u;
  }
  return h;
}

long rolling(const int *v, int n) {
  long acc = 0;
  for (int i = 0; i < n; i = i + 1) {
    acc = acc * 31 + v[i] - 7;
  }
  return acc;
}

int main() {
  int values[6] = {3, -1, 4, -1, 5, -9};
  std::printf("%u\n", fnv1a("hello"));
  std::printf("%u\n", fnv1a(""));
  std::printf("%ld\n", rolling(values, 6));
  std::printf("%ld\n", rolling(values, 0));
  return fnv1a("x") % 7;
}
