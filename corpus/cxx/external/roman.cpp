// In the style of the classic Roman numeral conversion exercise (greedy over subtractive pairs). Own code.
#include "charybdis.hpp"

constexpr std::size_t SYMBOLS = 13UZ;

void print_symbol(std::size_t i);

std::uint32_t to_roman(std::uint32_t n);

void print_symbol(std::size_t i) {
  switch (i) {
    case 0UZ: {
      cb::print("M");
      break;
    }
    case 1UZ: {
      cb::print("CM");
      break;
    }
    case 2UZ: {
      cb::print("D");
      break;
    }
    case 3UZ: {
      cb::print("CD");
      break;
    }
    case 4UZ: {
      cb::print("C");
      break;
    }
    case 5UZ: {
      cb::print("XC");
      break;
    }
    case 6UZ: {
      cb::print("L");
      break;
    }
    case 7UZ: {
      cb::print("XL");
      break;
    }
    case 8UZ: {
      cb::print("X");
      break;
    }
    case 9UZ: {
      cb::print("IX");
      break;
    }
    case 10UZ: {
      cb::print("V");
      break;
    }
    case 11UZ: {
      cb::print("IV");
      break;
    }
    case 12UZ: {
      cb::print("I");
      break;
    }
    default: {
      cb::abort();
      break;
    }
  }
}

std::uint32_t to_roman(std::uint32_t n) {
  const std::array<std::uint32_t, SYMBOLS> values = std::array<std::uint32_t, SYMBOLS>{1000U, 900U, 500U, 400U, 100U, 90U, 50U, 40U, 10U, 9U, 5U, 4U, 1U};
  std::uint32_t printed = 0U;
  for (const std::size_t i : cb::range(0UZ, SYMBOLS)) {
    while (n >= values[i]) {
      print_symbol(i);
      n = cb::sub(n, values[i]);
      printed = cb::add(printed, 1U);
    }
  }
  return printed;
}

int main() {
  const std::array<std::uint32_t, 8> xs = std::array<std::uint32_t, 8>{1U, 4U, 9U, 14U, 40U, 1994U, 2024U, 3999U};
  std::uint32_t total = 0U;
  for (const std::uint32_t x : xs) {
    cb::print(x);
    cb::print(" = ");
    const std::uint32_t k = to_roman(x);
    cb::println("");
    total = cb::add(total, k);
  }
  cb::print("symbols printed: ");
  cb::println(total);
  return 0;
}
