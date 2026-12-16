#include <cstdint>
#include <cstdio>

namespace geom {
struct Vec { std::int32_t x; };
}

namespace geom {
std::int32_t norm(const Vec& v) { return v.x * v.x; }
}

int main() {
  geom::Vec v{9};
  // ADL finds geom::norm without qualification
  std::printf("checksum=%d\n", norm(v));
  return 0;
}
