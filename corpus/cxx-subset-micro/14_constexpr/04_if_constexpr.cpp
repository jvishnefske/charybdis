#include <cstdint>
#include <cstdio>
#include <type_traits>

template <typename T>
std::int32_t tag_of(T x) {
  if constexpr (std::is_same_v<T, std::int32_t>) {
    return x + 100;
  } else {
    return static_cast<std::int32_t>(x) + 200;
  }
}

int main() {
  std::printf("checksum=%d\n", tag_of(std::int32_t{5}) + tag_of(std::int64_t{7}));
  return 0;
}
