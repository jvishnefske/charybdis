#include <cstdint>
#include <cstdio>
#include <optional>

std::optional<std::int32_t> safe_div(std::int32_t a, std::int32_t b) {
  if (b == 0) return std::nullopt;
  return std::make_optional(a / b);
}

int main() {
  std::optional<std::int32_t> x = safe_div(42, 6);
  std::optional<std::int32_t> y = safe_div(42, 0);
  std::printf("checksum=%d\n", x.value_or(0) + y.value_or(99));
  return 0;
}
