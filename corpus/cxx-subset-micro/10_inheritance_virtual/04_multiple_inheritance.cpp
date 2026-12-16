#include <cstdint>
#include <cstdio>

struct A { std::int32_t a; };
struct B { std::int32_t b; };
struct C : A, B { std::int32_t c; };

int main() {
  C obj{{1}, {2}, 3};
  std::printf("checksum=%d\n", obj.a + obj.b + obj.c);
  return 0;
}
