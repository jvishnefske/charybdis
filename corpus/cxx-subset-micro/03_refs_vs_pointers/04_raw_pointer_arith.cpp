#include <cstdint>
#include <cstdio>

std::int32_t sum_ptr(const std::int32_t* p, std::size_t n) {
  std::int32_t acc = 0;
  for (std::size_t i = 0; i < n; ++i) {
    acc += *(p + i);
  }
  return acc;
}

int main() {
  std::int32_t arr[4] = {10, 20, 30, 40};
  std::printf("checksum=%d\n", sum_ptr(arr, 4));
  return 0;
}
