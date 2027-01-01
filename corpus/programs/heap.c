/* The C library functions Scylla translates itself: malloc, calloc, free,
 * memcpy and memset, in the shapes it matches. The output must reach
 * Scylla without a libc header (Scylla stops at <stdlib.h>), so the
 * pipeline has to declare these functions on its own. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint32_t sum(const uint32_t *v, uint32_t n) {
  uint32_t s = 0;
  for (uint32_t i = 0; i < n; i++) {
    s += v[i];
  }
  return s;
}

int main(void) {
  uint32_t n = 6;
  uint32_t *a = malloc(n * sizeof(uint32_t));
  uint32_t *b = calloc(n, sizeof(uint32_t));
  for (uint32_t i = 0; i < n; i++) {
    a[i] = i * i + 1;
  }
  printf("%u %u\n", sum(a, n), sum(b, n));
  memcpy(b, a, n * sizeof(uint32_t));
  memset(a, 0, n * sizeof(uint32_t));
  printf("%u %u\n", sum(a, n), sum(b, n));
  uint32_t total = sum(b, n);
  free(a);
  free(b);
  if (total != 61) {
    return 3;
  }
  return (int)(total % 50);
}
