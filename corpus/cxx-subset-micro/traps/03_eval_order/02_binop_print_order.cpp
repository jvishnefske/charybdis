#include <cstdint>
#include <cstdio>
std::int32_t emit(std::int32_t v) { std::printf("e%d ", v); std::fflush(stdout); return v; }
std::int32_t sub2(std::int32_t a, std::int32_t b) { return a - b; }
int main() {
  std::int32_t r = sub2(emit(1), emit(2));
  std::printf("r=%d\n", r);
  return 0;
}
