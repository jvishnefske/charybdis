#include "charybdis.hpp"

// switch on integers: one label, several labels per arm, negative labels,
// default, arms that return, and arms that continue the enclosing loop.

std::int32_t days_in_month(std::int32_t month);

void print_digit_name(std::uint8_t d);

std::int32_t days_in_month(std::int32_t month) {
  switch (month) {
    case 2: {
      return 28;
    }
    case 4:
    case 6:
    case 9:
    case 11: {
      return 30;
    }
    case 1:
    case 3:
    case 5:
    case 7:
    case 8:
    case 10:
    case 12: {
      return 31;
    }
    default: {
      return 0;
    }
  }
}

void print_digit_name(std::uint8_t d) {
  switch (d) {
    case 0: {
      cb::println("zero");
      break;
    }
    case 1: {
      cb::println("one");
      break;
    }
    case 2: {
      cb::println("two");
      break;
    }
    default: {
      cb::println("many");
      break;
    }
  }
}

int main() {
  std::int32_t year = 0;
  for (const std::int32_t m : cb::range(0, 14)) {
    const std::int32_t d = days_in_month(m);
    cb::print(d);
    cb::print(" ");
    year = cb::add(year, d);
  }
  cb::println("");
  cb::println(year);
  for (const std::uint8_t d : cb::range(std::uint8_t{0}, std::uint8_t{4})) {
    print_digit_name(d);
  }
  std::int32_t score = 0;
  for (const std::int32_t i : cb::range(-2, 6)) {
    switch (i) {
      case -2:
      case -1: {
        score = cb::sub(score, 10);
        break;
      }
      case 3: {
        continue;
      }
      case 0: {
        score = cb::mul(score, 2);
        break;
      }
      default: {
        score = cb::add(score, i);
        break;
      }
    }
    cb::print(score);
    cb::print(" ");
  }
  cb::println("");
  const std::uint64_t big = 10000000000UL;
  switch (big) {
    case 10000000000UL: {
      cb::println("ten billion");
      break;
    }
    default: {
      cb::println("other");
      break;
    }
  }
  return 0;
}
