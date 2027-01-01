// Generic helpers the program only uses with integers: each type parameter
// becomes cb::Integer, the image of a Rust `T: cb::Integer` generic.
#include <cstdint>
#include <cstdio>

template <typename T> T clampTo(T v, T lo, T hi) { return v < lo ? lo : (v > hi ? hi : v); }

template <class T> T gcd(T a, T b) {
  while (b != 0) {
    T t = a % b;
    a = b;
    b = t;
  }
  return a;
}

template <typename T> int digits(T v) {
  int n = 1;
  while (v >= 10) {
    v /= 10;
    ++n;
  }
  return n;
}

// Instantiated from another template's body.
template <typename T> T lcm(T a, T b) { return a / gcd(a, b) * b; }

int main() {
  std::printf("%d %ld\n", clampTo(7, 0, 5), clampTo(-9L, -3L, 3L));
  std::printf("%u %lu\n", gcd(12U, 18U), gcd(270UL, 192UL));
  std::printf("%d %d %d\n", digits(7), digits(std::uint8_t{200}), digits(std::int16_t{12345}));
  std::printf("%lld\n", lcm(21LL, 6LL));
  return 0;
}
