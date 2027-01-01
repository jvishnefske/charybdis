#include <cstdint>
#include <cstdio>

static std::int32_t copies = 0;

struct Tracked {
  std::int32_t v;
  Tracked(std::int32_t x) : v(x) {}
  Tracked(const Tracked& o) : v(o.v) { copies += 1; }
};

std::int32_t take(Tracked t) { return t.v; }

int main() {
  Tracked a(5);
  std::int32_t s = take(a) + take(a);
  std::printf("checksum=%d\n", s * 10 + copies);
  return 0;
}
