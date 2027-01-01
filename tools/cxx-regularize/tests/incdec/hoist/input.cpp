#include <cstdio>

// Compound assignments whose right operand has side effects: it is
// evaluated first into a constant, as C++17 sequences it before the left.
int calls = 0;

int next_cost() {
  ++calls;
  return calls * 3;
}

long total = 0;

long add_to_total(long x) {
  total += 1000; // the call also writes the left operand
  return x;
}

int main() {
  long sum = 0;
  sum += next_cost();
  sum -= next_cost();
  sum *= next_cost();
  // The right operand writes the left operand: it still runs first.
  total += add_to_total(7);
  // The right operand's own increments are moved out of the statement.
  int prices[4] = {10, 20, 30, 40};
  int k = 0;
  long bill = 0;
  bill += prices[k++];
  bill += prices[k++] * 2;
  // A narrow right operand keeps its type.
  short delta = -2;
  int base = 7;
  base += delta;
  std::printf("%ld %d %ld %ld %d %d\n", sum, calls, total, bill, k, base);
  return 0;
}
