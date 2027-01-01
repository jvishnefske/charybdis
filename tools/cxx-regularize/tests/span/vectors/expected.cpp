#include "charybdis.hpp"
#include <array>
#include <cstdio>
#include <vector>

// Callers hand over the storage of a vector or a std::array with data().
long dot(std::span<const long> x, std::span<const long> y, unsigned long n) {
  long acc = 0;
  for (unsigned long i = 0; i < n; ++i) {
    acc += x[i] * y[i];
  }
  return acc;
}

void fill(std::span<unsigned char> buf, unsigned long n, unsigned char v) {
  for (unsigned long i = 0; i < n; ++i) {
    buf[i] = static_cast<unsigned char>(v + i);
  }
}

int main() {
  std::vector<long> a = {1, 2, 3, 4};
  std::array<long, 4> b = {10, 20, 30, 40};
  std::printf("%ld\n", dot(a, b, 4));
  std::vector<unsigned char> bytes(6);
  fill(bytes, bytes.size(), 'a');
  for (unsigned long i = 0; i < bytes.size(); ++i) {
    std::printf("%c", bytes[i]);
  }
  std::printf("\n");
  return 0;
}
