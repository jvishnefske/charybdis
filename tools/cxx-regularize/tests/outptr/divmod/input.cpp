#include <cstdio>

// Quotient and remainder through out parameters, the C way.
void divmod(int a, int b, int *q, int *r) {
  *q = a / b;
  *r = a % b;
}

int digitSum(int n) {
  int sum = 0;
  while (n > 0) {
    int q = 0;
    int r = 0;
    divmod(n, 10, &q, &r);
    sum += r;
    n = q;
  }
  return sum;
}

int main() {
  int q = 0;
  int r = 0;
  divmod(17, 5, &q, &r);
  std::printf("%d %d\n", q, r);
  std::printf("%d\n", digitSum(98765));
  return 0;
}
