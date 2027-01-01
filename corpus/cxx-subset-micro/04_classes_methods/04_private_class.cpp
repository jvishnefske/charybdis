#include <cstdint>
#include <cstdio>

class Secret {
  std::int32_t x_;
 public:
  explicit Secret(std::int32_t x) : x_(x) {}
  std::int32_t get() const { return x_; }
};

int main() {
  Secret s(33);
  std::printf("checksum=%d\n", s.get());
  return 0;
}
