#include "charybdis.hpp"

// S1 constructors: a constructor with a member-init list, called P(args),
// whose image is a `new` associated function; the initialisers may compute.

struct Fraction {
  std::int64_t num;
  std::int64_t den;
  Fraction(std::int64_t num, std::int64_t den) : num(num), den(den) {}
  Fraction mul(const Fraction& o) const;
  void print() const;
};

struct Temperature {
  std::int32_t kelvin;
  Temperature(std::int32_t celsius) : kelvin(cb::add(celsius, 273)) {}
  std::int32_t celsius() const;
};

std::int64_t gcd(std::int64_t a, std::int64_t b);

Fraction Fraction::mul(const Fraction& o) const {
  const std::int64_t n = cb::mul(this->num, o.num);
  const std::int64_t d = cb::mul(this->den, o.den);
  const std::int64_t g = gcd(n, d);
  return Fraction(cb::div(n, g), cb::div(d, g));
}

void Fraction::print() const {
  cb::print(this->num);
  cb::print("/");
  cb::println(this->den);
}

std::int32_t Temperature::celsius() const {
  return cb::sub(this->kelvin, 273);
}

std::int64_t gcd(std::int64_t a, std::int64_t b) {
  std::int64_t x = a < 0L ? cb::neg(a) : a;
  std::int64_t y = b < 0L ? cb::neg(b) : b;
  while (y != 0L) {
    const std::int64_t t = cb::rem(x, y);
    x = y;
    y = t;
  }
  return x;
}

int main() {
  const Fraction half = Fraction(1L, 2L);
  const Fraction two_thirds = Fraction(2L, 3L);
  half.print();
  const Fraction p = half.mul(two_thirds);
  p.print();
  Fraction acc = Fraction(1L, 1L);
  for (const std::int64_t i : cb::range(2L, 8L)) {
    acc = acc.mul(Fraction(i, cb::add(i, 1L)));
  }
  acc.print();
  const Temperature t = Temperature(25);
  cb::println(t.kelvin);
  cb::println(t.celsius());
  const Temperature cold = Temperature(-273);
  cb::println(cold.kelvin);
  return 0;
}
