#include <cstdint>
#include <cstdio>

int main() {
  std::int32_t acc = 0;
  auto inc = [&]() { acc += 3; };
  auto dbl = [&]() { acc *= 2; };
  inc();
  dbl();
  inc();
  std::printf("checksum=%d\n", acc);
  return 0;
}
