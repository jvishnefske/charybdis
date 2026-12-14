#include "charybdis.hpp"

// S1 Result<T, E> as std::expected<T, E>: success through
// std::expected<T, E>{std::in_place, e}, failure through std::unexpected(e),
// has_value, value and error, and errors passed up through callers.

enum class ParseError : std::int32_t { Empty = 1, BadDigit = 2, Overflow = 3 };

std::expected<std::int32_t, ParseError> parse(std::span<const std::uint8_t> text);

std::expected<std::int32_t, ParseError> parse_sum(std::span<const std::uint8_t> a, std::span<const std::uint8_t> b);

void report(const std::expected<std::int32_t, ParseError>& r);

std::expected<std::int32_t, ParseError> parse(std::span<const std::uint8_t> text) {
  if (text.empty()) {
    return std::unexpected(ParseError::Empty);
  }
  std::int32_t v = 0;
  for (const std::uint8_t c : text) {
    if (c < std::uint8_t{48} || c > std::uint8_t{57}) {
      return std::unexpected(ParseError::BadDigit);
    }
    const std::int32_t d = static_cast<std::int32_t>(cb::sub(c, std::uint8_t{48}));
    if (v > cb::div(cb::sub(std::numeric_limits<std::int32_t>::max(), d), 10)) {
      return std::unexpected(ParseError::Overflow);
    }
    v = cb::add(cb::mul(v, 10), d);
  }
  return std::expected<std::int32_t, ParseError>{std::in_place, v};
}

std::expected<std::int32_t, ParseError> parse_sum(std::span<const std::uint8_t> a, std::span<const std::uint8_t> b) {
  const std::expected<std::int32_t, ParseError> x = parse(a);
  if (!x.has_value()) {
    return std::unexpected(x.error());
  }
  const std::expected<std::int32_t, ParseError> y = parse(b);
  if (!y.has_value()) {
    return std::unexpected(y.error());
  }
  return std::expected<std::int32_t, ParseError>{std::in_place, cb::add(x.value(), y.value())};
}

void report(const std::expected<std::int32_t, ParseError>& r) {
  if (r.has_value()) {
    cb::print("ok ");
    cb::println(r.value());
  } else {
    cb::print("error ");
    cb::println(static_cast<std::int32_t>(r.error()));
  }
}

int main() {
  const std::array<std::uint8_t, 3> n123 = std::array<std::uint8_t, 3>{std::uint8_t{49}, std::uint8_t{50}, std::uint8_t{51}};
  const std::array<std::uint8_t, 2> bad = std::array<std::uint8_t, 2>{std::uint8_t{52}, std::uint8_t{120}};
  const std::array<std::uint8_t, 10> big = cb::array_repeat<std::uint8_t, 10>(std::uint8_t{57});
  const std::array<std::uint8_t, 10> max = std::array<std::uint8_t, 10>{std::uint8_t{50}, std::uint8_t{49}, std::uint8_t{52}, std::uint8_t{55}, std::uint8_t{52}, std::uint8_t{56}, std::uint8_t{51}, std::uint8_t{54}, std::uint8_t{52}, std::uint8_t{55}};
  const std::vector<std::uint8_t> empty = std::vector<std::uint8_t>{};
  report(parse(n123));
  report(parse(bad));
  report(parse(big));
  report(parse(max));
  report(parse(empty));
  report(parse_sum(n123, n123));
  report(parse_sum(n123, bad));
  report(parse_sum(empty, bad));
  const std::expected<std::int32_t, ParseError> r = parse(bad);
  std::int32_t code = 0;
  if (!r.has_value()) {
    code = static_cast<std::int32_t>(r.error());
  }
  return code;
}
