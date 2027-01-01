#include <cstdint>
#include <cstdio>

int main() {
  std::int32_t r = 0;
  try {
    try {
      throw 9;
    } catch (int e) {
      r += e;
      throw;
    }
  } catch (int e) {
    r += e * 10;
  }
  std::printf("checksum=%d\n", r);
  return 0;
}
