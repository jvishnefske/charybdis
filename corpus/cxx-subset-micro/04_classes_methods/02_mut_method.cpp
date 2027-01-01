#include <cstdint>
#include <cstdio>

struct Counter {
  std::int32_t n;
  void add(std::int32_t d) { this->n += d; }
};

int main() {
  Counter c{5};
  c.add(10);
  c.add(7);
  std::printf("checksum=%d\n", c.n);
  return 0;
}
