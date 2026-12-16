#include <cstdint>
#include <cstdio>
#include <memory>

struct Shape {
  virtual ~Shape() = default;
  virtual std::int32_t area() const = 0;
};

struct Square : Shape {
  std::int32_t s;
  explicit Square(std::int32_t s) : s(s) {}
  std::int32_t area() const override { return s * s; }
};

int main() {
  std::unique_ptr<Shape> p = std::make_unique<Square>(6);
  std::printf("checksum=%d\n", p->area());
  return 0;
}
