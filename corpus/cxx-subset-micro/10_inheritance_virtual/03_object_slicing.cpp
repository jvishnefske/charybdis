#include <cstdint>
#include <cstdio>

struct Base {
  std::int32_t x;
  explicit Base(std::int32_t x) : x(x) {}
  virtual ~Base() = default;
  virtual std::int32_t val() const { return x; }
};

struct Derived : Base {
  std::int32_t y;
  Derived(std::int32_t x, std::int32_t y) : Base{x}, y(y) {}
  std::int32_t val() const override { return x + y; }
};

int main() {
  Derived d(10, 50);
  Base sliced = d;
  std::printf("checksum=%d\n", sliced.val());
  return 0;
}
