#include "slice_rt.hpp"

struct Pair {
  std::int32_t a;
  std::int32_t b;
};

void swap_fields(Pair& p) {
  const std::int32_t tmp = p.a;
  p.a = p.b;
  p.b = tmp;
}

void scale_pair(Pair& p, std::int32_t k) {
  p.a = p.a * k;
  p.b = p.b * k;
}

int main() {
  Pair p = Pair{.a = 7, .b = 13};
  swap_fields(p);
  scale_pair(p, 3);
  slice_rt::println(p.a * 100 + p.b);
  return 0;
}
