#include "charybdis.hpp"

// std::optional: std::nullopt, std::make_optional, has_value, value,
// value_or, optionals as return values, fields and vector elements.

struct Slot {
  std::int32_t key;
  std::optional<std::uint32_t> value;
};

std::optional<std::size_t> find(std::span<const std::int32_t> xs, std::int32_t target);

std::optional<std::int32_t> checked_div(std::int32_t a, std::int32_t b);

std::optional<std::size_t> find(std::span<const std::int32_t> xs, std::int32_t target) {
  for (const std::size_t i : cb::range(0UZ, xs.size())) {
    if (xs[i] == target) {
      return std::make_optional(i);
    }
  }
  return std::nullopt;
}

std::optional<std::int32_t> checked_div(std::int32_t a, std::int32_t b) {
  if (b == 0) {
    return std::nullopt;
  }
  if (a == std::numeric_limits<std::int32_t>::min() && b == -1) {
    return std::nullopt;
  }
  return std::make_optional(cb::div(a, b));
}

int main() {
  const std::array<std::int32_t, 5> xs = std::array<std::int32_t, 5>{4, 8, 15, 16, 23};
  const std::optional<std::size_t> hit = find(xs, 15);
  const std::optional<std::size_t> miss = find(xs, 42);
  cb::println(hit.has_value());
  cb::println(hit.value());
  cb::println(miss.has_value());
  cb::println(miss.value_or(99UZ));
  cb::println(hit.value_or(99UZ));
  const std::optional<std::int32_t> d1 = checked_div(7, 2);
  const std::optional<std::int32_t> d2 = checked_div(7, 0);
  const std::optional<std::int32_t> d3 = checked_div(std::numeric_limits<std::int32_t>::min(), -1);
  cb::println(d1.value_or(-1));
  cb::println(d2.value_or(-1));
  cb::println(d3.value_or(-1));
  std::optional<std::int64_t> best = std::nullopt;
  const std::array<std::int64_t, 4> cands = std::array<std::int64_t, 4>{-5L, 12L, 3L, 12L};
  for (const std::int64_t c : cands) {
    if (!best.has_value() || c > best.value()) {
      best = std::make_optional(c);
    }
  }
  cb::println(best.value());
  best = std::nullopt;
  cb::println(best.has_value());
  std::array<Slot, 3> slots = std::array<Slot, 3>{Slot{.key = 1, .value = std::nullopt}, Slot{.key = 2, .value = std::make_optional(20U)}, Slot{.key = 3, .value = std::nullopt}};
  slots[2].value = std::make_optional(30U);
  std::uint32_t total = 0U;
  for (const Slot& s : slots) {
    total = cb::add(total, s.value.value_or(1U));
    if (s.value.has_value()) {
      cb::print(s.key);
      cb::print("=");
      cb::print(s.value.value());
      cb::print(" ");
    }
  }
  cb::println("");
  cb::println(total);
  std::vector<std::optional<bool>> answers = std::vector<std::optional<bool>>{};
  answers.push_back(std::make_optional(true));
  answers.push_back(std::nullopt);
  answers.push_back(std::make_optional(false));
  std::int32_t known = 0;
  for (const std::optional<bool>& a : answers) {
    if (a.has_value()) {
      known = cb::add(known, 1);
    }
  }
  cb::println(known);
  cb::println(answers[2].value());
  return known;
}
