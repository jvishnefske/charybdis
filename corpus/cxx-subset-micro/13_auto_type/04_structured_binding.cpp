#include <cstdint>
#include <cstdio>

struct Pair { std::int32_t a; std::int32_t b; };

int main() {
  Pair p{9, 14};
  auto [x, y] = p;
  std::printf("checksum=%d\n", x + y);
  return 0;
}
