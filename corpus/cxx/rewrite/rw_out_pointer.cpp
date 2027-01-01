// Rewrite target: out-pointer parameters. The rewriter must turn each
// `T* out` that is only written through into a `T&` parameter, drop the
// `&` at the call sites, turn the `const int*` + length into
// std::span<const std::int32_t>, the `const char*` text into
// std::string_view (and `char` into std::uint8_t), and `int` into
// std::int32_t.
#include <cstdio>

void divmod(int a, int b, int *q, int *r) {
  *q = a / b;
  *r = a % b;
}

bool parse_digit(char c, int *value) {
  if (c >= '0' && c <= '9') {
    *value = c - '0';
    return true;
  }
  return false;
}

void min_max(const int *v, int n, int *lo, int *hi) {
  *lo = v[0];
  *hi = v[0];
  for (int i = 1; i < n; ++i) {
    if (v[i] < *lo) {
      *lo = v[i];
    }
    if (v[i] > *hi) {
      *hi = v[i];
    }
  }
}

int main() {
  int q = 0;
  int r = 0;
  divmod(47, 5, &q, &r);
  printf("47 / 5 = %d rem %d\n", q, r);
  divmod(-47, 5, &q, &r);
  printf("-47 / 5 = %d rem %d\n", q, r);
  const char *text = "7x3";
  int total = 0;
  for (int i = 0; text[i] != '\0'; i++) {
    int d = 0;
    if (parse_digit(text[i], &d)) {
      total += d;
    } else {
      printf("skip %d\n", i);
    }
  }
  printf("digit total = %d\n", total);
  int v[5] = {12, -4, 30, 7, 0};
  int lo = 0;
  int hi = 0;
  min_max(v, 5, &lo, &hi);
  printf("min %d max %d\n", lo, hi);
  return 0;
}
