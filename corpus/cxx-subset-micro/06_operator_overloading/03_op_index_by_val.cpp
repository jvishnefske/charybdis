#include <cstdint>
#include <cstdio>

struct DoubleSeq {
  std::int32_t base;
  std::int32_t operator[](std::size_t i) const {
    return base + static_cast<std::int32_t>(i) * 2;
  }
};

int main() {
  DoubleSeq d{10};
  std::printf("checksum=%d\n", d[0] + d[3] + d[5]);
  return 0;
}
