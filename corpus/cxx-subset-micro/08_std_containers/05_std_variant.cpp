#include <cstdint>
#include <cstdio>
#include <string>
#include <variant>

using Val = std::variant<std::int32_t, std::string>;

std::int32_t measure(const Val& v) {
  if (v.index() == 0) return std::get<0>(v);
  return static_cast<std::int32_t>(std::get<1>(v).size());
}

int main() {
  Val a{std::int32_t{40}};
  Val b{std::string{"abc"}};
  std::printf("checksum=%d\n", measure(a) + measure(b));
  return 0;
}
