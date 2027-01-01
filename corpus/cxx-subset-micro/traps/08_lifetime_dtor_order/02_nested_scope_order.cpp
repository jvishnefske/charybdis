#include <cstdint>
#include <cstdio>
struct G { std::int32_t id; ~G() { std::printf("d%d ", id); } };
int main() {
  { G a{1}; { G b{2}; } std::printf("mid "); }
  std::printf("end\n");
  return 0;
}
