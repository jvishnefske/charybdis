#include <cstdint>
#include <cstdio>

struct Top { std::int32_t t = 5; };
struct Left : virtual Top { std::int32_t l = 10; };
struct Right : virtual Top { std::int32_t r = 20; };
struct Bottom : Left, Right {};

int main() {
  Bottom b{};
  std::printf("checksum=%d\n", b.t + b.l + b.r);
  return 0;
}
