#include <cstdint>
#include <cstdio>
#include <string>

int main() {
  std::string s{"hello"};
  s.append("_rust");
  std::int32_t sum = 0;
  for (std::size_t i = 0; i < s.size(); ++i) {
    sum += static_cast<std::int32_t>(static_cast<std::uint8_t>(s[i]));
  }
  std::printf("checksum=%d\n", sum);
  return 0;
}
