#include <cstdint>
#include <cstdio>
#include <variant>

struct Circle { std::int32_t r; };
struct Box { std::int32_t w; std::int32_t h; };
using Shape = std::variant<Circle, Box>;

std::int32_t score(const Shape& s) {
  switch (s.index()) {
    case 0: {
      const Circle& c = std::get<0>(s);
      return c.r * c.r * 3;
    }
    case 1: {
      const Box& b = std::get<1>(s);
      return b.w * b.h;
    }
  }
  return 0;
}

int main() {
  Shape a{Circle{5}};
  Shape b{Box{4, 7}};
  std::printf("checksum=%d\n", score(a) + score(b));
  return 0;
}
