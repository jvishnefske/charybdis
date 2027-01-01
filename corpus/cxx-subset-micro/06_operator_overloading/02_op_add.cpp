#include <cstdint>
#include <cstdio>

struct Vec2 {
  std::int32_t x;
  std::int32_t y;
  Vec2 operator+(const Vec2& o) const { return Vec2{x + o.x, y + o.y}; }
};

int main() {
  Vec2 r = Vec2{3, 4} + Vec2{5, 6};
  std::printf("checksum=%d\n", r.x * 100 + r.y);
  return 0;
}
