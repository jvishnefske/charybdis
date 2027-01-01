#include <cstdint>
#include <cstdio>

enum class Color : std::int32_t { Red = 0, Green = 1, Blue = 2 };

std::int32_t weight(Color c) {
  switch (c) {
    case Color::Red: return 10;
    case Color::Green: return 20;
    case Color::Blue: return 30;
  }
  return 0;
}

int main() {
  std::int32_t s = weight(Color::Red) + weight(Color::Green) + weight(Color::Blue);
  std::printf("checksum=%d\n", s);
  return 0;
}
