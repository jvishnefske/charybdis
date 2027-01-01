#include <cstdint>
#include <cstdio>

struct Affine {
  std::int32_t a;
  std::int32_t b;
  std::int32_t operator()(std::int32_t x) const { return a * x + b; }
};

int main() {
  Affine f{3, 5};
  std::printf("checksum=%d\n", f(4) + f(7));
  return 0;
}
