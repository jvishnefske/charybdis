#include <cstdint>
#include <cstdio>

struct Box { std::int32_t v; };

int main() {
  Box b{25};
  const auto& r = b;
  std::printf("checksum=%d\n", r.v + 5);
  return 0;
}
