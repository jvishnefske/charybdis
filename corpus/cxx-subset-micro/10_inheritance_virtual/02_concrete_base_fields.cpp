#include <cstdint>
#include <cstdio>

struct Base { std::int32_t x; };
struct Derived : Base { std::int32_t y; };

int main() {
  Derived d{{10}, 20};
  std::printf("checksum=%d\n", d.x + d.y);
  return 0;
}
