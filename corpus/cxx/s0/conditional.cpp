#include "charybdis.hpp"

// The conditional operator ?: on integers, bools, enums and structs,
// nested, and with operands that would abort if both were evaluated.

enum class Parity : std::int32_t { Even = 0, Odd = 1 };

struct Pair {
  std::int32_t a;
  std::int32_t b;
};

std::int32_t abs_value(std::int32_t x);

std::int32_t clamp(std::int32_t x, std::int32_t lo, std::int32_t hi);

std::int32_t abs_value(std::int32_t x) {
  return x < 0 ? cb::neg(x) : x;
}

std::int32_t clamp(std::int32_t x, std::int32_t lo, std::int32_t hi) {
  return x < lo ? lo : x > hi ? hi : x;
}

int main() {
  cb::println(abs_value(-17));
  cb::println(abs_value(17));
  cb::println(clamp(-5, 0, 10));
  cb::println(clamp(5, 0, 10));
  cb::println(clamp(50, 0, 10));
  for (const std::int32_t i : cb::range(0, 5)) {
    const Parity p = cb::rem(i, 2) == 0 ? Parity::Even : Parity::Odd;
    cb::print(static_cast<std::int32_t>(p));
  }
  cb::println("");
  const std::int32_t zero = 0;
  const std::int32_t safe = zero == 0 ? 0 : cb::div(100, zero);
  cb::println(safe);
  const std::array<std::int32_t, 2> arr = std::array<std::int32_t, 2>{8, 9};
  const std::size_t idx = 5UZ;
  const std::int32_t pick = idx < arr.size() ? arr[idx] : -1;
  cb::println(pick);
  const Pair p1 = Pair{.a = 1, .b = 2};
  const Pair p2 = Pair{.a = 3, .b = 4};
  const Pair chosen = abs_value(-3) > 2 ? p2 : p1;
  cb::println(chosen.a);
  const bool big = chosen.b > 3 ? true : false;
  cb::println(big);
  const std::uint8_t narrow = big ? std::uint8_t{255} : std::uint8_t{0};
  cb::println(narrow);
  return 0;
}
