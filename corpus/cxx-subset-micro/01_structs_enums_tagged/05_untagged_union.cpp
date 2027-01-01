#include <cstdint>
#include <cstdio>

union RawWord {
  std::uint32_t u;
  std::uint8_t bytes[4];
};

int main() {
  RawWord w{};
  w.u = 0x01020304U;
  std::uint32_t s = static_cast<std::uint32_t>(w.bytes[0]) +
                    static_cast<std::uint32_t>(w.bytes[1]) +
                    static_cast<std::uint32_t>(w.bytes[2]) +
                    static_cast<std::uint32_t>(w.bytes[3]);
  std::printf("checksum=%u\n", s);
  return 0;
}
