#include <cstdint>
#include <cstdio>

struct Range3 {
  std::int32_t data[3];
  const std::int32_t* begin() const { return data; }
  const std::int32_t* end() const { return data + 3; }
};

int main() {
  Range3 r{{7, 8, 9}};
  std::int32_t s = 0;
  for (std::int32_t x : r) s += x;
  std::printf("checksum=%d\n", s);
  return 0;
}
