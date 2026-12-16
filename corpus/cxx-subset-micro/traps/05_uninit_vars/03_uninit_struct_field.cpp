#include <cstdint>
#include <cstdio>
struct S { std::int32_t a; std::int32_t b; };
int main() {
  S s;
  s.a = 1;
  std::printf("%d\n", s.a + s.b);
  return 0;
}
