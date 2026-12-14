#include <cstdio>
#include <vector>

// Lambdas keep their closure types; what they return is spelled.
int main() {
  std::vector<int> xs = {5, -2, 9, 4, -7, 3};
  const auto square = [](int x) { return x * x; };
  auto sum = 0;
  for (const auto x : xs) {
    sum += square(x);
  }
  auto positives = 0U;
  const auto count_pos = [&](const std::vector<int> &v) {
    for (const auto x : v) {
      if (x > 0) {
        ++positives;
      }
    }
  };
  count_pos(xs);
  auto twice = [](auto v) { return v + v; };
  auto t = twice(21);
  auto big = square(1000) > 999999;
  std::printf("%d %u %d %d\n", sum, positives, t, big ? 1 : 0);
  return 0;
}
