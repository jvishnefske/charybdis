// In the style of the classic Luhn (mod 10) checksum (Hans Peter Luhn). Own code.
#include "charybdis.hpp"

bool luhn_valid(std::span<const std::uint8_t> digits);

std::uint8_t luhn_check_digit(std::span<const std::uint8_t> payload);

bool luhn_valid(std::span<const std::uint8_t> digits) {
  std::uint32_t sum = 0U;
  bool dbl = false;
  std::size_t i = digits.size();
  while (i > 0UZ) {
    i = cb::sub(i, 1UZ);
    std::uint32_t d = static_cast<std::uint32_t>(digits[i]);
    if (dbl) {
      d = cb::mul(d, 2U);
      if (d > 9U) {
        d = cb::sub(d, 9U);
      }
    }
    sum = cb::add(sum, d);
    dbl = !dbl;
  }
  return cb::rem(sum, 10U) == 0U;
}

std::uint8_t luhn_check_digit(std::span<const std::uint8_t> payload) {
  std::uint32_t sum = 0U;
  bool dbl = true;
  std::size_t i = payload.size();
  while (i > 0UZ) {
    i = cb::sub(i, 1UZ);
    std::uint32_t d = static_cast<std::uint32_t>(payload[i]);
    if (dbl) {
      d = cb::mul(d, 2U);
      if (d > 9U) {
        d = cb::sub(d, 9U);
      }
    }
    sum = cb::add(sum, d);
    dbl = !dbl;
  }
  return cb::narrow<std::uint8_t>(cb::rem(cb::sub(10U, cb::rem(sum, 10U)), 10U));
}

int main() {
  const std::array<std::uint8_t, 11> good = std::array<std::uint8_t, 11>{std::uint8_t{7}, std::uint8_t{9}, std::uint8_t{9}, std::uint8_t{2}, std::uint8_t{7}, std::uint8_t{3}, std::uint8_t{9}, std::uint8_t{8}, std::uint8_t{7}, std::uint8_t{1}, std::uint8_t{3}};
  const std::array<std::uint8_t, 11> bad = std::array<std::uint8_t, 11>{std::uint8_t{7}, std::uint8_t{9}, std::uint8_t{9}, std::uint8_t{2}, std::uint8_t{7}, std::uint8_t{3}, std::uint8_t{9}, std::uint8_t{8}, std::uint8_t{7}, std::uint8_t{1}, std::uint8_t{0}};
  const std::array<std::uint8_t, 16> card = std::array<std::uint8_t, 16>{std::uint8_t{4}, std::uint8_t{5}, std::uint8_t{3}, std::uint8_t{9}, std::uint8_t{1}, std::uint8_t{4}, std::uint8_t{8}, std::uint8_t{8}, std::uint8_t{0}, std::uint8_t{3}, std::uint8_t{4}, std::uint8_t{3}, std::uint8_t{6}, std::uint8_t{4}, std::uint8_t{6}, std::uint8_t{7}};
  const std::array<std::uint8_t, 10> payload = std::array<std::uint8_t, 10>{std::uint8_t{7}, std::uint8_t{9}, std::uint8_t{9}, std::uint8_t{2}, std::uint8_t{7}, std::uint8_t{3}, std::uint8_t{9}, std::uint8_t{8}, std::uint8_t{7}, std::uint8_t{1}};
  std::int32_t valid = 0;
  const bool g = luhn_valid(good);
  const bool b = luhn_valid(bad);
  const bool c = luhn_valid(card);
  cb::print("79927398713: ");
  cb::println(g);
  cb::print("79927398710: ");
  cb::println(b);
  cb::print("4539148803436467: ");
  cb::println(c);
  cb::print("check digit of 7992739871: ");
  cb::println(luhn_check_digit(payload));
  const std::array<bool, 3> results = std::array<bool, 3>{g, b, c};
  for (const bool v : results) {
    if (v) {
      valid = cb::add(valid, 1);
    }
  }
  return valid;
}
