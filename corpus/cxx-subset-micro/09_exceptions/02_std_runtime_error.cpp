#include <cstdint>
#include <cstdio>
#include <stdexcept>

std::int32_t parse_pos(std::int32_t x) {
  if (x <= 0) throw std::runtime_error("neg");
  return x;
}

int main() {
  std::int32_t out = 0;
  try {
    out = parse_pos(0);
  } catch (const std::exception&) {
    out = 77;
  }
  std::printf("checksum=%d\n", out);
  return 0;
}
