#include <cstdio>
#include <vector>

// Loops that are not counting loops become while loops.
int collatz_steps(long n) {
  int steps = 0;
  for (; n != 1; ++steps) {
    if (n % 2 == 0)
      n /= 2;
    else
      n = 3 * n + 1;
  }
  return steps;
}

int main() {
  // Inclusive bound, decreasing, a step of two.
  for (int i = 1; i <= 3; ++i) {
    std::printf("%d ", i);
  }
  std::printf("\n");
  for (int i = 3; i >= -2; --i)
    std::printf("%d ", i);
  std::printf("\n");
  for (int i = 0; i < 10; i += 3) {
    std::printf("<%d>", i);
  }
  std::printf("\n");
  // Two variables and a comma in the step.
  for (int lo = 0, hi = 7; lo < hi; ++lo, --hi) {
    std::printf("(%d,%d)", lo, hi);
  }
  std::printf("\n");
  // No condition: the loop ends with break.
  int budget = 5;
  for (;;) {
    if (--budget < 0) {
      break;
    }
    std::printf("b%d ", budget);
  }
  std::printf("\n");
  // The body declares a variable at its top level: it is wrapped so the
  // step does not see it.
  int acc = 0;
  for (int i = 0; i < 20; i += 4) {
    int sq = i * i;
    acc += sq;
  }
  std::printf("acc=%d\n", acc);
  // An iterator loop: the step is a class type operator.
  std::vector<int> v = {5, 6, 7};
  for (std::vector<int>::iterator it = v.begin(); it != v.end(); ++it) {
    *it *= 2;
  }
  for (std::size_t i = 0; i < v.size(); ++i) {
    std::printf("v%zu=%d ", i, v[i]);
  }
  std::printf("\n");
  // A for directly under an if without braces, and an empty body.
  int x = 0;
  if (acc > 0)
    for (x = 1; x < 100; x *= 3)
      ;
  std::printf("x=%d collatz=%d\n", x, collatz_steps(27));
  return 0;
}
