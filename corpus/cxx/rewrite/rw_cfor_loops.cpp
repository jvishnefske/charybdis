// Rewrite target: C-style for loops. The rewriter must turn
// `for (int i = a; i < b; i++)` into `for (const std::int32_t i :
// cb::range(a, b))`, and every other shape (a downward count, a step of
// 2, a condition that is not `i < b`, a body that writes `i`, `break`)
// into an initialised local plus a `while` loop with the step at the end
// of the body (and before each `continue`).
#include <cstdio>

int main() {
  int sum = 0;
  for (int i = 0; i < 10; i++) {
    sum += i;
  }
  printf("up %d\n", sum);
  for (int i = 5; i > 0; i--) {
    printf("%d ", i);
  }
  printf("\n");
  for (int i = 0; i <= 20; i += 4) {
    printf("%d ", i);
  }
  printf("\n");
  int odd = 0;
  for (int i = 0; i < 12; ++i) {
    if (i % 2 == 0) {
      continue;
    }
    odd += i;
  }
  printf("odd %d\n", odd);
  int first_square = -1;
  for (int i = 1; i * i < 1000; i++) {
    if (i * i > 200) {
      first_square = i * i;
      break;
    }
  }
  printf("first square above 200: %d\n", first_square);
  int pairs = 0;
  for (int i = 0; i < 4; i++) {
    for (int j = i + 1; j < 4; j++) {
      pairs++;
    }
  }
  printf("pairs %d\n", pairs);
  for (unsigned bits = 0x2Du; bits != 0; bits >>= 1) {
    printf("%u", bits & 1u);
  }
  printf("\n");
  return 0;
}
