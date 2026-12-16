#include <cstdint>
#include <cstdio>

template <typename T>
T max_val(T a, T b) {
  return a > b ? a : b;
}

int main() {
  std::int32_t m1 = max_val<std::int32_t>(12, 25);
  std::int64_t m2 = max_val<std::int64_t>(100, 40);
  std::printf("checksum=%lld\n", static_cast<long long>(m1) + static_cast<long long>(m2));
  return 0;
}
