#include "charybdis.hpp"

// A histogram of byte values in buckets, with a typedef, auto, unsigned
// wrap-around and a bar chart.

template <cb::Integer T> T max_of(const T *v, std::int32_t n) {
  T best = v[0];
  {
    std::int32_t i = 1;
    while (i < n) {
      if (v[i] > best) {
        best = v[i];
      }
      i = cb::add(i, 1);
    }
  }
  return best;
}

int main() {
  std::uint8_t data[12] = {3, 250, 17, 17, 128, 0, 255, 64, 64, 64, 200, 9};
  std::int32_t buckets[4] = {0, 0, 0, 0};
  for (const std::int32_t i : cb::range(0, 12)) {
    const std::int32_t b = cb::div(static_cast<std::int32_t>(data[i]), 64);
    buckets[b] = cb::add(buckets[b], 1);
  }
  std::uint32_t checksum = 0;
  for (const std::int32_t i : cb::range(0, 12)) {
    checksum = cb::wrapping_add(cb::wrapping_mul(checksum, 33U), static_cast<std::uint32_t>(data[i]));
  }
  const std::int32_t tallest = max_of(buckets, 4);
  for (const std::int32_t b : cb::range(0, 4)) {
    std::printf("%3d-%3d ", cb::mul(b, 64), cb::add(cb::mul(b, 64), 63));
    {
      std::int32_t k = 0;
      while (k < buckets[b]) {
        cb::print("#");
        k = cb::add(k, 1);
      }
    }
    cb::print("\n");
  }
  {
    const std::int32_t t0 = static_cast<std::int32_t>(max_of(data, 12));
    cb::print("tallest ");
    cb::print(tallest);
    cb::print(" checksum ");
    cb::print(checksum);
    cb::print(" max byte ");
    cb::println(t0);
  }
  return 0;
}
