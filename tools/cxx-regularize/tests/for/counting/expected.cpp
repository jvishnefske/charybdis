#include "charybdis.hpp"
#include <cstddef>
#include <cstdio>

// Counting loops of every shape the pass turns into cb::range.
const int kRows = 3;

long sum_to(int n) {
  long total = 0;
  for (const std::int32_t i : cb::range(0, n)) {
    total += i;
  }
  return total;
}

unsigned long weigh(const unsigned char *data, std::size_t len) {
  unsigned long w = 0;
  for (const std::size_t i : cb::range(0UZ, len)) {
    w = w * 3 + data[i];
  }
  return w;
}

int main() {
  // Literal bounds, a negative start, the step spelled three ways.
  for (const std::int32_t i : cb::range(-3, 3)) {
    std::printf("%d ", i);
  }
  std::printf("\n");
  for (const std::int64_t k : cb::range(0L, 4L))
    std::printf("[%ld]", k * k);
  std::printf("\n");
  // An empty range: the start is not below the end.
  for (const std::int32_t i : cb::range(10, 5)) {
    std::printf("never %d\n", i);
  }
  // A const global bound, a narrow type, an unsigned type.
  for (const std::int32_t r : cb::range(0, kRows)) {
    std::printf("row %d\n", r);
  }
  for (const std::int16_t s : cb::range(std::int16_t{100}, std::int16_t{103})) {
    std::printf("s=%d ", s);
  }
  std::printf("\n");
  for (const std::uint32_t u : cb::range(4000000000U, 4000000002U)) {
    std::printf("u=%u ", u);
  }
  std::printf("\n");
  unsigned char bytes[5] = {1, 2, 3, 250, 251};
  for (const std::size_t i : cb::range(0UZ, sizeof(bytes) / sizeof(bytes[0]))) {
    if (bytes[i] > 200) {
      break;
    }
    if (bytes[i] == 2) {
      continue;
    }
    std::printf("b%zu=%d ", i, bytes[i]);
  }
  std::printf("\n");
  // A start of another type is converted as the declaration converts it.
  long from = 2;
  int to = 6;
  for (const std::int32_t i : cb::range(static_cast<std::int32_t>(from), to)) {
    std::printf("%d", i);
  }
  std::printf("\n");
  // A loop whose body is empty.
  for (const std::int32_t i : cb::range(0, 3)) {
  }
  std::printf("%ld %lu\n", sum_to(100), weigh(bytes, 5));
  return 0;
}
