#include <cstdint>
#include <cstdio>

int main() {
  auto dbl = [](auto x) { return x + x; };
  std::int32_t a = dbl(std::int32_t{5});
  std::int64_t b = dbl(std::int64_t{100});
  std::printf("checksum=%lld\n", static_cast<long long>(a) + b);
  return 0;
}
