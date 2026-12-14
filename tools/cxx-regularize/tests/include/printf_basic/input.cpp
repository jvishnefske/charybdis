#include <cstdio>
#include <cstddef>
#include <limits>

// A small table report in the printf style ordinary code uses.
struct Item {
  const char *name;
  int qty;
  unsigned price;
};

static const Item items[] = {{"bolt", 120, 3}, {"nut", -2, 1}, {"washer", 0, 4000000000U}};

int main() {
  const std::size_t n = sizeof(items) / sizeof(items[0]);
  printf("%zu items\n", n);
  for (std::size_t i = 0; i < n; ++i) {
    printf("%-8s", items[i].name); // a flag: kept
    printf(" qty=%d price=%u\n", items[i].qty, items[i].price);
  }
  for (int i = 0; i < 0; ++i) {
    printf("never %d\n", i);
  }
  int lo = std::numeric_limits<int>::min();
  int hi = std::numeric_limits<int>::max();
  printf("%d %d\n", lo, hi);
  printf("%i|%u|%ld|%lu\n", -1, -1, -1L, 18446744073709551615UL);
  printf("%d%%\n", 50);
  short s = -7;
  unsigned short us = 65535;
  signed char sc = -128;
  printf("%d %d %d\n", s, us, sc);
  printf("%u\n", lo);
  printf("tab\there \"quoted\" back\\slash\n");
  printf("no newline");
  printf("\n");
  printf("two\nlines\n");
  printf("cut\0hidden\n");
  std::printf("%s and %s\n", "lit", items[0].name);
  return 0;
}
