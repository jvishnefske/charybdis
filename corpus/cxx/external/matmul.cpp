// In the style of the classic triple-loop matrix multiplication benchmark. Own code.
#include "charybdis.hpp"

constexpr std::size_t N = 4UZ;

std::array<std::array<std::int64_t, N>, N> multiply(const std::array<std::array<std::int64_t, N>, N>& a, const std::array<std::array<std::int64_t, N>, N>& b);

void show(const std::array<std::array<std::int64_t, N>, N>& m);

std::array<std::array<std::int64_t, N>, N> multiply(const std::array<std::array<std::int64_t, N>, N>& a, const std::array<std::array<std::int64_t, N>, N>& b) {
  std::array<std::array<std::int64_t, N>, N> c = cb::array_repeat<std::array<std::int64_t, N>, N>(cb::array_repeat<std::int64_t, N>(0L));
  for (const std::size_t i : cb::range(0UZ, N)) {
    for (const std::size_t j : cb::range(0UZ, N)) {
      std::int64_t s = 0L;
      for (const std::size_t k : cb::range(0UZ, N)) {
        s = cb::add(s, cb::mul(a[i][k], b[k][j]));
      }
      c[i][j] = s;
    }
  }
  return c;
}

void show(const std::array<std::array<std::int64_t, N>, N>& m) {
  for (const std::array<std::int64_t, N>& row : m) {
    for (const std::int64_t x : row) {
      cb::print(x);
      cb::print(" ");
    }
    cb::println("");
  }
}

int main() {
  const std::array<std::array<std::int64_t, N>, N> a = std::array<std::array<std::int64_t, N>, N>{std::array<std::int64_t, N>{1L, 2L, 3L, 4L}, std::array<std::int64_t, N>{5L, 6L, 7L, 8L}, std::array<std::int64_t, N>{9L, 10L, 11L, 12L}, std::array<std::int64_t, N>{13L, 14L, 15L, 16L}};
  std::array<std::array<std::int64_t, N>, N> id = cb::array_repeat<std::array<std::int64_t, N>, N>(cb::array_repeat<std::int64_t, N>(0L));
  for (const std::size_t i : cb::range(0UZ, N)) {
    id[i][i] = 1L;
  }
  const std::array<std::array<std::int64_t, N>, N> same = multiply(a, id);
  show(same);
  cb::println("--");
  std::array<std::array<std::int64_t, N>, N> p = a;
  for (const std::size_t step : cb::range(0UZ, 5UZ)) {
    p = multiply(p, a);
    cb::print("a^");
    cb::print(cb::add(step, 2UZ));
    cb::print(" trace ");
    std::int64_t t = 0L;
    for (const std::size_t i : cb::range(0UZ, N)) {
      t = cb::add(t, p[i][i]);
    }
    cb::println(t);
  }
  show(p);
  return 0;
}
