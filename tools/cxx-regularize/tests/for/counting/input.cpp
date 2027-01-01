#include <cstddef>
#include <cstdio>

// Counting loops of every shape the pass turns into cb::range.
const int kRows = 3;

long sum_to(int n) {
  long total = 0;
  for (int i = 0; i < n; ++i) {
    total += i;
  }
  return total;
}

unsigned long weigh(const unsigned char *data, std::size_t len) {
  unsigned long w = 0;
  for (std::size_t i = 0; i < len; i++) {
    w = w * 3 + data[i];
  }
  return w;
}

int main() {
  // Literal bounds, a negative start, the step spelled three ways.
  for (int i = -3; i < 3; i += 1) {
    std::printf("%d ", i);
  }
  std::printf("\n");
  for (long k = 0; k < 4; k = k + 1)
    std::printf("[%ld]", k * k);
  std::printf("\n");
  // An empty range: the start is not below the end.
  for (int i = 10; i < 5; ++i) {
    std::printf("never %d\n", i);
  }
  // A const global bound, a narrow type, an unsigned type.
  for (int r = 0; r < kRows; ++r) {
    std::printf("row %d\n", r);
  }
  for (short s = 100; s < 103; ++s) {
    std::printf("s=%d ", s);
  }
  std::printf("\n");
  for (unsigned u = 4000000000U; u < 4000000002U; ++u) {
    std::printf("u=%u ", u);
  }
  std::printf("\n");
  unsigned char bytes[5] = {1, 2, 3, 250, 251};
  for (std::size_t i = 0; i < sizeof(bytes) / sizeof(bytes[0]); ++i) {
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
  for (int i = from; i < to; ++i) {
    std::printf("%d", i);
  }
  std::printf("\n");
  // A loop whose body is empty.
  for (int i = 0; i < 3; ++i) {
  }
  std::printf("%ld %lu\n", sum_to(100), weigh(bytes, 5));
  return 0;
}
