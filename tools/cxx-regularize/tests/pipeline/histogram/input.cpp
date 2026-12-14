#include <cstdio>

// A histogram of byte values in buckets, with a typedef, auto, unsigned
// wrap-around and a bar chart.
typedef unsigned char byte;

template <typename T> T max_of(const T *v, int n) {
  T best = v[0];
  for (int i = 1; i < n; ++i) {
    if (v[i] > best) {
      best = v[i];
    }
  }
  return best;
}

int main() {
  byte data[12] = {3, 250, 17, 17, 128, 0, 255, 64, 64, 64, 200, 9};
  int buckets[4] = {0, 0, 0, 0};
  for (int i = 0; i < 12; ++i) {
    auto b = data[i] / 64;
    buckets[b]++;
  }
  unsigned checksum = 0;
  for (int i = 0; i < 12; ++i) {
    checksum = checksum * 33 + data[i];
  }
  int tallest = max_of(buckets, 4);
  for (int b = 0; b < 4; ++b) {
    std::printf("%3d-%3d ", b * 64, b * 64 + 63);
    for (int k = 0; k < buckets[b]; ++k) {
      std::putchar('#');
    }
    std::printf("\n");
  }
  std::printf("tallest %d checksum %u max byte %d\n", tallest, checksum, max_of(data, 12));
  return 0;
}
