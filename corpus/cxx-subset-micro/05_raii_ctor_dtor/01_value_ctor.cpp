#include <cstdint>
#include <cstdio>

struct Acc {
  std::int32_t v;
  Acc(std::int32_t x) : v(x * 2) {}
};

int main() {
  Acc a(19);
  std::printf("checksum=%d\n", a.v);
  return 0;
}
