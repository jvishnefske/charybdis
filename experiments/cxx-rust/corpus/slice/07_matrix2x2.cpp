#include "slice_rt.hpp"

struct Mat2 {
  std::array<std::int32_t, 4> m;
};

Mat2 mul_mat(const Mat2& a, const Mat2& b) {
  const std::int32_t c0 = a.m[0] * b.m[0] + a.m[1] * b.m[2];
  const std::int32_t c1 = a.m[0] * b.m[1] + a.m[1] * b.m[3];
  const std::int32_t c2 = a.m[2] * b.m[0] + a.m[3] * b.m[2];
  const std::int32_t c3 = a.m[2] * b.m[1] + a.m[3] * b.m[3];
  return Mat2{.m = std::array<std::int32_t, 4>{c0, c1, c2, c3}};
}

int main() {
  const Mat2 fib = Mat2{.m = std::array<std::int32_t, 4>{1, 1, 1, 0}};
  Mat2 cur = Mat2{.m = std::array<std::int32_t, 4>{1, 0, 0, 1}};
  for (std::size_t i = 0; i < 10; ++i) {
    cur = mul_mat(cur, fib);
  }
  slice_rt::println(cur.m[0] * 1000 + cur.m[1]);
  return 0;
}
