#include "charybdis.hpp"

// The five arithmetic helpers on signed operands: rounding of / and % with
// negative operands, the edges that stay in range, and negation.

void show(std::string_view label, std::int32_t v);

void show64(std::string_view label, std::int64_t v);

void show(std::string_view label, std::int32_t v) {
  cb::print(label);
  cb::print(" = ");
  cb::println(v);
}

void show64(std::string_view label, std::int64_t v) {
  cb::print(label);
  cb::print(" = ");
  cb::println(v);
}

int main() {
  const std::int32_t max = std::numeric_limits<std::int32_t>::max();
  const std::int32_t min = std::numeric_limits<std::int32_t>::min();
  show("7 + 5", cb::add(7, 5));
  show("7 - 12", cb::sub(7, 12));
  show("-7 * 6", cb::mul(-7, 6));
  show("7 / 2", cb::div(7, 2));
  show("-7 / 2", cb::div(-7, 2));
  show("7 / -2", cb::div(7, -2));
  show("-7 / -2", cb::div(-7, -2));
  show("7 % 3", cb::rem(7, 3));
  show("-7 % 3", cb::rem(-7, 3));
  show("7 % -3", cb::rem(7, -3));
  show("-7 % -3", cb::rem(-7, -3));
  show("max + 0", cb::add(max, 0));
  show("max - max", cb::sub(max, max));
  show("min + max", cb::add(min, max));
  show("min / 1", cb::div(min, 1));
  show("min % 1", cb::rem(min, 1));
  show("min / 2", cb::div(min, 2));
  show("max * -1", cb::mul(max, -1));
  show("-(max)", cb::neg(max));
  show("-(-9)", cb::neg(-9));
  show("46340 * 46340", cb::mul(46340, 46340));
  show64("i64 big product", cb::mul(3037000499L, 3037000499L));
  show64("i64 -9 / 4", cb::div(-9L, 4L));
  show64("i64 -9 % 4", cb::rem(-9L, 4L));
  show64("i64 min / -2", cb::div(std::numeric_limits<std::int64_t>::min(), -2L));
  std::int32_t acc = 0;
  for (const std::int32_t i : cb::range(-5, 6)) {
    acc = cb::add(acc, cb::mul(i, cb::rem(i, 3)));
  }
  show("sum i*(i%3) over -5..6", acc);
  return 0;
}
