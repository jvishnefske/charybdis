// In the style of the classic Euclid GCD / LCM exercise (iterative and recursive). Own code.
#include "charybdis.hpp"

std::uint64_t gcd(std::uint64_t a, std::uint64_t b);

std::uint64_t gcd_rec(std::uint64_t a, std::uint64_t b);

std::uint64_t lcm(std::uint64_t a, std::uint64_t b);

std::uint64_t gcd(std::uint64_t a, std::uint64_t b) {
  while (b != 0UL) {
    const std::uint64_t t = cb::rem(a, b);
    a = b;
    b = t;
  }
  return a;
}

std::uint64_t gcd_rec(std::uint64_t a, std::uint64_t b) {
  if (b == 0UL) {
    return a;
  }
  return gcd_rec(b, cb::rem(a, b));
}

std::uint64_t lcm(std::uint64_t a, std::uint64_t b) {
  if (a == 0UL || b == 0UL) {
    return 0UL;
  }
  const std::uint64_t g = gcd(a, b);
  return cb::mul(cb::div(a, g), b);
}

int main() {
  const std::array<std::uint64_t, 5> xs = std::array<std::uint64_t, 5>{48UL, 1071UL, 0UL, 17UL, 1000000007UL};
  const std::array<std::uint64_t, 5> ys = std::array<std::uint64_t, 5>{18UL, 462UL, 9UL, 31UL, 998244353UL};
  for (const std::size_t i : cb::range(0UZ, 5UZ)) {
    const std::uint64_t g = gcd(xs[i], ys[i]);
    const std::uint64_t h = gcd_rec(xs[i], ys[i]);
    const std::uint64_t l = lcm(xs[i], ys[i]);
    cb::print("gcd(");
    cb::print(xs[i]);
    cb::print(", ");
    cb::print(ys[i]);
    cb::print(") = ");
    cb::print(g);
    cb::print(", lcm = ");
    cb::println(l);
    if (g != h) {
      return 1;
    }
  }
  std::uint64_t acc = 1UL;
  for (const std::uint64_t k : cb::range(1UL, 21UL)) {
    acc = lcm(acc, k);
  }
  cb::print("lcm(1..20) = ");
  cb::println(acc);
  return 0;
}
