#include <cstdint>
#include <cstdio>

struct Point {
  std::int32_t x;
  std::int32_t y;
};

struct Rect {
  Point tl;
  Point br;
};

std::int32_t area(const Rect& r) {
  std::int32_t w = r.br.x - r.tl.x;
  std::int32_t h = r.br.y - r.tl.y;
  return w * h;
}

int main() {
  Rect r{Point{2, 3}, Point{12, 18}};
  std::printf("checksum=%d\n", area(r));
  return 0;
}
