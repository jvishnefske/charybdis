// In the style of the classic Collatz (3n + 1) longest-chain exercise (Project Euler 14). Own code.
#include "charybdis.hpp"

std::uint32_t steps(std::uint64_t n);

std::uint32_t steps(std::uint64_t n) {
  std::uint32_t count = 0U;
  while (n != 1UL) {
    if (cb::rem(n, 2UL) == 0UL) {
      n = cb::div(n, 2UL);
    } else {
      n = cb::add(cb::mul(n, 3UL), 1UL);
    }
    count = cb::add(count, 1U);
  }
  return count;
}

int main() {
  cb::print("steps(27) = ");
  cb::println(steps(27UL));
  std::uint64_t best = 1UL;
  std::uint32_t best_steps = 0U;
  for (const std::uint64_t n : cb::range(1UL, 100000UL)) {
    const std::uint32_t s = steps(n);
    if (s > best_steps) {
      best = n;
      best_steps = s;
    }
  }
  cb::print("longest below 100000: ");
  cb::print(best);
  cb::print(" with ");
  cb::print(best_steps);
  cb::println(" steps");
  return 0;
}
