#include <cstdint>
#include <cstdio>
struct G { std::int32_t id; ~G() { std::printf("d%d ", id); } };
struct Pair { G first; G second; };
int main() {
  { Pair p{G{1}, G{2}}; }
  std::printf("end\n");
  return 0;
}
