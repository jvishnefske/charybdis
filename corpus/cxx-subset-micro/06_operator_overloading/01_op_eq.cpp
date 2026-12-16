#include <cstdint>
#include <cstdio>

struct Vec2 {
  std::int32_t x;
  std::int32_t y;
  bool operator==(const Vec2& o) const { return x == o.x && y == o.y; }
};

int main() {
  Vec2 a{1, 2};
  Vec2 b{1, 2};
  Vec2 c{1, 3};
  std::int32_t s = (a == b ? 10 : 0) + (a == c ? 1 : 0);
  std::printf("checksum=%d\n", s);
  return 0;
}
