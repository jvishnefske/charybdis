#include "slice_rt.hpp"

std::int64_t gcd(std::int64_t a, std::int64_t b) {
  std::int64_t x = a;
  std::int64_t y = b;
  while (y != 0) {
    const std::int64_t r = x % y;
    x = y;
    y = r;
  }
  return x;
}

std::int64_t lcm(std::int64_t a, std::int64_t b) {
  const std::int64_t g = gcd(a, b);
  return (a / g) * b;
}

int main() {
  const std::array<std::int64_t, 5> nums = std::array<std::int64_t, 5>{12LL, 18LL, 24LL, 30LL, 42LL};
  std::int64_t cur_g = nums[0];
  std::int64_t cur_l = nums[0];
  for (std::size_t i = 1; i < 5; ++i) {
    cur_g = gcd(cur_g, nums[i]);
    cur_l = lcm(cur_l, nums[i]);
  }
  slice_rt::println(cur_l + cur_g);
  return 0;
}
