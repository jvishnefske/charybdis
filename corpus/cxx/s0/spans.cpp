#include "charybdis.hpp"

// std::span parameters: read-only (std::span<const T>) and mutable
// (std::span<T>), built from arrays and vectors, size(), indexing,
// subspan and first, and a span passed on to another function.

std::int32_t sum(std::span<const std::int32_t> s);

std::int32_t sum_rec(std::span<const std::int32_t> s);

void fill_squares(std::span<std::int32_t> s);

void prefix_sums(std::span<std::int32_t> s);

std::int32_t max_of_first(std::span<const std::int32_t> s, std::size_t n);

void negate_tail(std::span<std::int32_t> s, std::size_t from);

std::int32_t sum(std::span<const std::int32_t> s) {
  std::int32_t t = 0;
  for (const std::int32_t x : s) {
    t = cb::add(t, x);
  }
  return t;
}

std::int32_t sum_rec(std::span<const std::int32_t> s) {
  if (s.empty()) {
    return 0;
  }
  const std::int32_t rest = sum_rec(s.subspan(1UZ));
  return cb::add(s[0], rest);
}

void fill_squares(std::span<std::int32_t> s) {
  for (const std::size_t i : cb::range(0UZ, s.size())) {
    const std::int32_t k = cb::narrow<std::int32_t>(i);
    s[i] = cb::mul(k, k);
  }
}

void prefix_sums(std::span<std::int32_t> s) {
  for (const std::size_t i : cb::range(1UZ, s.size())) {
    s[i] = cb::add(s[i], s[cb::sub(i, 1UZ)]);
  }
}

std::int32_t max_of_first(std::span<const std::int32_t> s, std::size_t n) {
  std::int32_t best = std::numeric_limits<std::int32_t>::min();
  for (const std::int32_t x : s.first(n)) {
    if (x > best) {
      best = x;
    }
  }
  return best;
}

void negate_tail(std::span<std::int32_t> s, std::size_t from) {
  for (std::int32_t& x : s.subspan(from)) {
    x = cb::neg(x);
  }
}

int main() {
  std::array<std::int32_t, 6> a = cb::array_repeat<std::int32_t, 6>(0);
  fill_squares(a);
  cb::println(sum(a));
  cb::println(sum_rec(a));
  prefix_sums(a);
  for (const std::int32_t x : a) {
    cb::print(x);
    cb::print(" ");
  }
  cb::println("");
  cb::println(max_of_first(a, 3UZ));
  cb::println(max_of_first(a, 6UZ));
  std::vector<std::int32_t> v = std::vector<std::int32_t>{5, -2, 8, 1};
  cb::println(sum(v));
  negate_tail(v, 2UZ);
  for (const std::int32_t x : v) {
    cb::print(x);
    cb::print(" ");
  }
  cb::println("");
  cb::println(sum_rec(v));
  negate_tail(v, 4UZ);
  cb::println(sum(v));
  const std::vector<std::int32_t> empty = std::vector<std::int32_t>{};
  cb::println(sum(empty));
  cb::println(max_of_first(empty, 0UZ));
  return 0;
}
