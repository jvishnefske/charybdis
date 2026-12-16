#include <cstdint>
#include <cstdio>

template <typename T>
struct Tag { static constexpr std::int32_t id = 1; };

template <>
struct Tag<std::int32_t> { static constexpr std::int32_t id = 42; };

int main() {
  std::printf("checksum=%d\n", Tag<std::int32_t>::id + Tag<std::int64_t>::id);
  return 0;
}
