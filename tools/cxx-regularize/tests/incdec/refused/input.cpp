#include <cstdio>
#include <stdexcept>

// Increments and compound assignments the pass cannot move or split.
int g_counter = 0;

int bump(int &x) { return x++; }

int index_of(int k) {
  std::printf("index %d ", k);
  return k % 3;
}

int risky(int x) {
  if (x > 100) {
    throw std::runtime_error("too big");
  }
  return x;
}

int main() {
  int data[3] = {5, 6, 7};
  // A condition.
  int n = 3;
  while (n-- > 0) {
    std::printf("n%d ", n);
  }
  std::printf("\n");
  // Under && and ?:: evaluated only sometimes.
  int i = 0;
  if (data[0] > 0 && data[i++] > 4) {
    std::printf("i=%d\n", i);
  }
  int j = 0;
  int pick = data[0] > 5 ? data[j++] : -1;
  // Named twice in the statement.
  int m = 1;
  int twice = m++ + m;
  // A global, and an address that escapes.
  int z = data[g_counter++];
  int e = 0;
  int *pe = &e;
  int w = data[e++] + *pe;
  // The left operand has an effect: evaluating it twice would repeat it.
  data[index_of(4)] += 10;
  // A compound assignment used as a value.
  int acc = 1;
  int shown = (acc += 4);
  std::printf("%d %d %d %d %d %d %d %d %d\n", j, pick, twice, z, w, e, data[1], acc, shown);
  // A function with a try block.
  int tries = 0;
  try {
    int got = risky(data[tries++]);
    std::printf("got %d tries %d\n", got, tries);
  } catch (const std::exception &) {
    std::printf("caught\n");
  }
  return bump(g_counter) - 1;
}
