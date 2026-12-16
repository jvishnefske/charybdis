#include <cstdint>
#include <cstdio>

struct Counter {
  std::int32_t n;
  std::int32_t doubled() const { return this->n * 2; }
};

int main() {
  Counter c{21};
  std::printf("checksum=%d\n", c.doubled());
  return 0;
}
