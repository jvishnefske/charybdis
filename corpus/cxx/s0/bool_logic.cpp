#include "charybdis.hpp"

// bool values, !, && and || (with their short circuit), and the six
// comparisons on several integer types.

bool noisy(std::string_view label, bool v);

bool noisy(std::string_view label, bool v) {
  cb::print("[");
  cb::print(label);
  cb::print("]");
  return v;
}

int main() {
  const bool t = true;
  const bool f = false;
  cb::println(t);
  cb::println(f);
  cb::println(!t);
  cb::println(t && f);
  cb::println(t || f);
  cb::println(!(t && f) == (!t || !f));
  cb::println(t != f);
  cb::println(t == !f);
  const std::int32_t a = -3;
  const std::int32_t b = 4;
  cb::println(a < b);
  cb::println(a <= b);
  cb::println(a > b);
  cb::println(a >= b);
  cb::println(a == b);
  cb::println(a != b);
  const std::uint8_t c = std::uint8_t{200};
  const std::uint8_t d = std::uint8_t{100};
  cb::println(c > d);
  cb::println(cb::wrapping_add(c, d) < d);
  const std::uint64_t e = std::numeric_limits<std::uint64_t>::max();
  cb::println(e > 0UL);
  cb::println(5UZ >= 5UZ);
  cb::println(std::int8_t{-1} < std::int8_t{0});
  cb::println(noisy("a", false) && noisy("b", true));
  cb::println(noisy("c", true) || noisy("d", true));
  cb::println(noisy("e", true) && noisy("f", false));
  cb::println(noisy("g", false) || noisy("h", false));
  bool flag = false;
  std::int32_t count = 0;
  for (const std::int32_t i : cb::range(0, 7)) {
    flag = !flag;
    if (flag && cb::rem(i, 3) != 0) {
      count = cb::add(count, 1);
    }
  }
  cb::println(flag);
  cb::println(count);
  return 0;
}
