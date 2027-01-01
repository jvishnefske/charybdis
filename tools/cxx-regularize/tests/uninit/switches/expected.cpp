#include <cstdio>

// Declarations inside switch bodies: a later case label may jump past
// them, which is allowed only while they have no initializer.
static int score(int op, int a, int b) {
  int result = 0;
  switch (op) {
  case 0: {
    int tmp = 0;
    tmp = a + b;
    result = tmp;
    break;
  }
  case 1:
    int prod;
    prod = a * b;
    result = prod;
    break;
  case 2:
    prod = a - b;
    result = prod;
    break;
  default:
    result = 0;
    break;
  }
  return result;
}

static int retry(int n) {
  int tries = 0;
again:
  int left;
  left = n - tries;
  ++tries;
  if (left > 1) {
    goto again;
  }
  return tries;
}

int main() {
  std::printf("%d %d %d %d %d\n", score(0, 6, 7), score(1, 6, 7), score(2, 6, 7), score(9, 1, 1), retry(4));
  return 0;
}
