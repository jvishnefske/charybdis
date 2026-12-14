#include "charybdis.hpp"

// value() of a std::expected that holds an error aborts (Rust: unwrap on
// Err panics). In C++ value() throws bad_expected_access, which nothing
// catches, so std::terminate aborts the process.

std::expected<std::uint32_t, std::int32_t> checked_sqrt(std::uint32_t n);

std::expected<std::uint32_t, std::int32_t> checked_sqrt(std::uint32_t n) {
  std::uint32_t r = 0U;
  while (cb::mul(cb::add(r, 1U), cb::add(r, 1U)) <= n) {
    r = cb::add(r, 1U);
  }
  if (cb::mul(r, r) != n) {
    return std::unexpected(cb::narrow<std::int32_t>(n));
  }
  return std::expected<std::uint32_t, std::int32_t>{std::in_place, r};
}

int main() {
  const std::array<std::uint32_t, 4> xs = std::array<std::uint32_t, 4>{49U, 144U, 50U, 81U};
  for (const std::uint32_t x : xs) {
    const std::expected<std::uint32_t, std::int32_t> r = checked_sqrt(x);
    cb::println(r.value());
  }
  return 0;
}
