// Rewrite target: pointer + length parameters. The rewriter must turn
// each `(const T* p, size_t n)` pair into std::span<const T> and each
// `(T* p, size_t n)` pair into std::span<T>, use .size() for n inside
// the function, pass the array (or `a + k, n - k` as subspan(k)) at the
// call sites, and turn the C array into std::array.
#include <cstddef>
#include <cstdio>

long dot(const int *a, const int *b, size_t n) {
  long s = 0;
  for (size_t i = 0; i < n; i++) {
    s += (long)a[i] * b[i];
  }
  return s;
}

void reverse(int *a, size_t n) {
  for (size_t i = 0; i < n / 2; i++) {
    int t = a[i];
    a[i] = a[n - 1 - i];
    a[n - 1 - i] = t;
  }
}

void print_all(const int *a, size_t n) {
  for (size_t i = 0; i < n; i++) {
    printf("%s%d", i == 0 ? "" : " ", a[i]);
  }
  printf("\n");
}

size_t count_below(const int *a, size_t n, int limit) {
  size_t c = 0;
  for (size_t i = 0; i < n; i++) {
    if (a[i] < limit) {
      c++;
    }
  }
  return c;
}

int main() {
  int a[5] = {1, 2, 3, 4, 5};
  int b[5] = {10, 20, 30, 40, 50};
  printf("dot %ld\n", dot(a, b, 5));
  reverse(a, 5);
  print_all(a, 5);
  reverse(b + 1, 3);
  print_all(b, 5);
  printf("tail dot %ld\n", dot(a + 2, b + 2, 3));
  printf("below 30: %zu\n", count_below(b, 5, 30));
  return 0;
}
