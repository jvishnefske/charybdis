#include <array>
#include <cstdint>
#include <cstdio>
struct G { std::int32_t id; ~G() { std::printf("d%d ", id); } };
int main() {
  { std::array<G, 3> a{G{1}, G{2}, G{3}}; }
  std::printf("end\n");
  return 0;
}
