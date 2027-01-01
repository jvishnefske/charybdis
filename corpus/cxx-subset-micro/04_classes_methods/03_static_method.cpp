#include <cstdint>
#include <cstdio>

struct Seed {
  std::int32_t v;
  static Seed make(std::int32_t x) { return Seed{x + 1}; }
};

int main() {
  Seed s = Seed::make(99);
  std::printf("checksum=%d\n", s.v);
  return 0;
}
