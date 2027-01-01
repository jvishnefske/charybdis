#include <cstdint>
#include <cstdio>
struct G { std::int32_t id; ~G() { std::printf("d%d ", id); } };
void use_g(const G& g) { std::printf("u%d ", g.id); }
int main() {
  use_g(G{7});
  std::printf("after\n");
  return 0;
}
