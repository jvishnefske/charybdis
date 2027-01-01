// In the style of the classic binary search over a sorted array (half-open interval). Own code.
#include "charybdis.hpp"

constexpr std::size_t N = 16UZ;

std::optional<std::size_t> find(std::span<const std::int64_t> a, std::int64_t key);

std::size_t lower_bound(std::span<const std::int64_t> a, std::int64_t key);

std::optional<std::size_t> find(std::span<const std::int64_t> a, std::int64_t key) {
  std::size_t lo = 0UZ;
  std::size_t hi = a.size();
  while (lo < hi) {
    const std::size_t mid = cb::add(lo, cb::div(cb::sub(hi, lo), 2UZ));
    if (a[mid] == key) {
      return std::make_optional(mid);
    } else if (a[mid] < key) {
      lo = cb::add(mid, 1UZ);
    } else {
      hi = mid;
    }
  }
  return std::nullopt;
}

std::size_t lower_bound(std::span<const std::int64_t> a, std::int64_t key) {
  std::size_t lo = 0UZ;
  std::size_t hi = a.size();
  while (lo < hi) {
    const std::size_t mid = cb::add(lo, cb::div(cb::sub(hi, lo), 2UZ));
    if (a[mid] < key) {
      lo = cb::add(mid, 1UZ);
    } else {
      hi = mid;
    }
  }
  return lo;
}

int main() {
  std::array<std::int64_t, N> a = cb::array_repeat<std::int64_t, N>(0L);
  for (const std::size_t i : cb::range(0UZ, N)) {
    const std::int64_t k = static_cast<std::int64_t>(i);
    a[i] = cb::sub(cb::mul(k, k), 50L);
  }
  const std::array<std::int64_t, 6> keys = std::array<std::int64_t, 6>{-50L, -49L, 31L, 32L, 175L, 1000L};
  std::int32_t found = 0;
  for (const std::int64_t key : keys) {
    const std::optional<std::size_t> r = find(a, key);
    cb::print(key);
    if (r.has_value()) {
      cb::print(" at ");
      cb::println(r.value());
      found = cb::add(found, 1);
    } else {
      cb::print(" absent, would go at ");
      cb::println(lower_bound(a, key));
    }
  }
  return found;
}
