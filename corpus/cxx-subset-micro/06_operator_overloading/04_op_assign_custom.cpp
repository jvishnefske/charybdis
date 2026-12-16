#include <cstdint>
#include <cstdio>

struct Clamped {
  std::int32_t v;
  Clamped& operator=(std::int32_t x) {
    v = x > 100 ? 100 : x;
    return *this;
  }
};

int main() {
  Clamped c{0};
  c = 150;
  std::printf("checksum=%d\n", c.v);
  return 0;
}
