#include <cstdint>
#include <cstdio>

struct Pair { std::int32_t a; std::int32_t b; };

std::int32_t dot(const Pair& p, const Pair& q) {
  return p.a * q.a + p.b * q.b;
}

int main() {
  Pair p{3, 4};
  Pair q{5, 6};
  std::printf("checksum=%d\n", dot(p, q));
  return 0;
}
