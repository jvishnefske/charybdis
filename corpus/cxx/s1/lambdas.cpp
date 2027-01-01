#include "charybdis.hpp"

// S1 closures: `const auto f = [&](T x) -> R { ... };` capturing locals by
// reference (read only), called like functions, with one or two parameters,
// bool results, captured containers, and closures used inside loops.

int main() {
  const std::int32_t k = 10;
  const auto add_k = [&](std::int32_t x) -> std::int32_t { return cb::add(x, k); };
  cb::println(add_k(5));
  cb::println(add_k(-20));
  const std::vector<std::int64_t> table = std::vector<std::int64_t>{1L, 1L, 2L, 6L, 24L, 120L};
  const auto fact = [&](std::size_t n) -> std::int64_t { return n < table.size() ? table[n] : -1L; };
  cb::println(fact(4UZ));
  cb::println(fact(9UZ));
  const std::uint32_t lo = 10U;
  const std::uint32_t hi = 20U;
  const auto in_range = [&](std::uint32_t x) -> bool { return x >= lo && x < hi; };
  std::uint32_t count = 0U;
  for (const std::uint32_t i : cb::range(0U, 50U)) {
    if (in_range(cb::rem(cb::mul(i, 7U), 31U))) {
      count = cb::add(count, 1U);
    }
  }
  cb::println(count);
  const auto weighted = [&](std::int32_t a, std::int32_t b) -> std::int32_t {
    const std::int32_t s = cb::add(cb::mul(a, 3), b);
    return cb::mul(s, k);
  };
  cb::println(weighted(2, 1));
  const auto loud = [&](std::int32_t x) -> std::int32_t {
    cb::print("loud ");
    cb::println(x);
    return cb::mul(x, 2);
  };
  const std::int32_t first = loud(1);
  const std::int32_t second = loud(first);
  cb::println(cb::add(first, second));
  std::int32_t acc = 0;
  for (const std::int32_t i : cb::range(1, 6)) {
    const std::int32_t w = weighted(i, i);
    acc = cb::add(acc, w);
  }
  cb::println(acc);
  return 0;
}
