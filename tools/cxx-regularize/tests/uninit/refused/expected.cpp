#include <cstddef>
#include <cstdio>
#include <cstring>

// Locals that stay uninitialized, each for its own reason.
#define SCRATCH(name) int name

struct Packet {
  unsigned char bytes[4];
  int len;
};

static int sum_bytes(const unsigned char *p, int n) {
  int s = 0;
  for (int i = 0; i < n; ++i) {
    s += p[i];
  }
  return s;
}

int main() {
  unsigned char buf[4];
  std::memcpy(buf, "abc", 4);
  std::byte flag;
  flag = std::byte{1};
  Packet pk;
  pk.len = 2;
  std::memcpy(pk.bytes, "xy", 2);
  volatile int ticks;
  ticks = 3;
  SCRATCH(tmp);
  tmp = 5;
  int n = 3;
  int vla[n];
  for (int i = 0; i < n; ++i) {
    vla[i] = i;
  }
  static int calls;
  ++calls;
  std::printf("%d %d %d %d %d %d %d\n", sum_bytes(buf, 3), static_cast<int>(flag), sum_bytes(pk.bytes, pk.len),
              static_cast<int>(ticks), tmp, vla[2], calls);
  return 0;
}
