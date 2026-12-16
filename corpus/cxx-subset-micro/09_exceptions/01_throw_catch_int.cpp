#include <cstdint>
#include <cstdio>

std::int32_t risky(std::int32_t x) {
  if (x < 0) throw 42;
  return x * 2;
}

int main() {
  std::int32_t r = 0;
  try {
    r = risky(-1);
  } catch (int e) {
    r = e;
  }
  std::printf("checksum=%d\n", r);
  return 0;
}
