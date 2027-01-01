#include <cstdint>
#include <cstdio>
#include <cstdlib>
std::int32_t log1() { std::printf("first\n"); std::fflush(stdout); return 1; }
std::int32_t boom() { std::abort(); return 2; }
std::int32_t add2(std::int32_t a, std::int32_t b) { return a + b; }
int main() {
  std::printf("%d\n", add2(log1(), boom()));
  return 0;
}
