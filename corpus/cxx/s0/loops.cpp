#include "charybdis.hpp"

// while loops, while (true) loops, break and continue, nested loops.

std::uint32_t collatz_steps(std::uint64_t n);

std::uint32_t collatz_steps(std::uint64_t n) {
  std::uint64_t v = n;
  std::uint32_t steps = 0U;
  while (v != 1UL) {
    if (cb::rem(v, 2UL) == 0UL) {
      v = cb::div(v, 2UL);
    } else {
      v = cb::add(cb::mul(v, 3UL), 1UL);
    }
    steps = cb::add(steps, 1U);
  }
  return steps;
}

int main() {
  cb::println(collatz_steps(27UL));
  cb::println(collatz_steps(1UL));
  std::int32_t i = 0;
  std::int32_t odd_sum = 0;
  while (i < 20) {
    i = cb::add(i, 1);
    if (cb::rem(i, 2) == 0) {
      continue;
    }
    odd_sum = cb::add(odd_sum, i);
  }
  cb::println(odd_sum);
  std::uint32_t n = 1U;
  while (true) {
    n = cb::mul(n, 3U);
    if (n > 1000U) {
      break;
    }
  }
  cb::println(n);
  std::int32_t outer = 0;
  std::int32_t pairs = 0;
  while (outer < 5) {
    std::int32_t inner = 0;
    while (true) {
      if (inner >= outer) {
        break;
      }
      if (cb::rem(cb::add(inner, outer), 3) == 0) {
        inner = cb::add(inner, 1);
        continue;
      }
      pairs = cb::add(pairs, 1);
      inner = cb::add(inner, 1);
    }
    outer = cb::add(outer, 1);
  }
  cb::println(pairs);
  std::uint8_t countdown = std::uint8_t{5};
  while (countdown > std::uint8_t{0}) {
    cb::print(countdown);
    cb::print(" ");
    countdown = cb::sub(countdown, std::uint8_t{1});
  }
  cb::println("liftoff");
  return 0;
}
