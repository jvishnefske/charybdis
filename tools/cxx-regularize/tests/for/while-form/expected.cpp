#include <cstdio>
#include <vector>

// Loops that are not counting loops become while loops.
int collatz_steps(long n) {
  int steps = 0;
  {
    while (n != 1) {
      if (n % 2 == 0)
        n /= 2;
      else
        n = 3 * n + 1;
      ++steps;
    }
  }
  return steps;
}

int main() {
  // Inclusive bound, decreasing, a step of two.
  {
    int i = 1;
    while (i <= 3) {
      std::printf("%d ", i);
      ++i;
    }
  }
  std::printf("\n");
  {
    int i = 3;
    while (i >= -2) {
      std::printf("%d ", i);
      --i;
    }
  }
  std::printf("\n");
  {
    int i = 0;
    while (i < 10) {
      std::printf("<%d>", i);
      i += 3;
    }
  }
  std::printf("\n");
  // Two variables and a comma in the step.
  {
    int lo = 0, hi = 7;
    while (lo < hi) {
      std::printf("(%d,%d)", lo, hi);
      ++lo;
      --hi;
    }
  }
  std::printf("\n");
  // No condition: the loop ends with break.
  int budget = 5;
  {
    while (true) {
      if (--budget < 0) {
        break;
      }
      std::printf("b%d ", budget);
    }
  }
  std::printf("\n");
  // The body declares a variable at its top level: it is wrapped so the
  // step does not see it.
  int acc = 0;
  {
    int i = 0;
    while (i < 20) {
      {
        int sq = i * i;
        acc += sq;
      }
      i += 4;
    }
  }
  std::printf("acc=%d\n", acc);
  // An iterator loop: the step is a class type operator.
  std::vector<int> v = {5, 6, 7};
  {
    std::vector<int>::iterator it = v.begin();
    while (it != v.end()) {
      *it *= 2;
      ++it;
    }
  }
  {
    std::size_t i = 0;
    while (i < v.size()) {
      std::printf("v%zu=%d ", i, v[i]);
      ++i;
    }
  }
  std::printf("\n");
  // A for directly under an if without braces, and an empty body.
  int x = 0;
  if (acc > 0)
    {
      x = 1;
      while (x < 100) {
        x *= 3;
      }
    }
  std::printf("x=%d collatz=%d\n", x, collatz_steps(27));
  return 0;
}
