#include <cstdio>

// A checksum over a small table, in the types ordinary code uses.
unsigned checksum(const unsigned char *data, unsigned long n) {
  unsigned sum = 0;
  for (unsigned long i = 0; i < n; ++i) {
    sum = sum * 31 + data[i];
  }
  return sum;
}

long scale(int x, short factor) { return static_cast<long>(x) * factor; }

int main() {
  unsigned char table[5] = {1, 2, 3, 250, 251};
  unsigned short width = 640;
  signed char delta = -3;
  int total = 0;
  for (int i = 0; i < 5; ++i) {
    total += table[i] + delta;
  }
  std::printf("%u %ld %d %u\n", checksum(table, 5), scale(total, 7), total, static_cast<unsigned>(width));
  return total > 0 ? 0 : 1;
}
