#include "charybdis.hpp"

// S1 associated functions: static member functions used as named
// constructors and helpers, called as T::f(...), next to const methods.

struct Money {
  std::int64_t cents;
  static Money from_parts(std::int64_t dollars, std::int64_t cents);
  static Money zero();
  static Money sum(std::span<const Money> xs);
  std::int64_t dollars() const;
  std::int64_t rest() const;
};

std::int64_t Money::dollars() const {
  return cb::div(this->cents, 100L);
}

std::int64_t Money::rest() const {
  return cb::rem(this->cents, 100L);
}

Money Money::from_parts(std::int64_t dollars, std::int64_t cents) {
  return Money{.cents = cb::add(cb::mul(dollars, 100L), cents)};
}

Money Money::zero() {
  return Money{.cents = 0L};
}

Money Money::sum(std::span<const Money> xs) {
  Money t = Money::zero();
  for (const Money& m : xs) {
    t.cents = cb::add(t.cents, m.cents);
  }
  return t;
}

int main() {
  const Money a = Money::from_parts(12L, 34L);
  const Money b = Money::from_parts(-3L, -50L);
  const Money z = Money::zero();
  cb::println(a.cents);
  cb::println(b.cents);
  cb::println(z.cents);
  const std::vector<Money> wallet = std::vector<Money>{a, b, Money::from_parts(100L, 1L)};
  const Money total = Money::sum(wallet);
  cb::print(total.dollars());
  cb::print(".");
  cb::println(total.rest());
  cb::print(b.dollars());
  cb::print(" ");
  cb::println(b.rest());
  return 0;
}
