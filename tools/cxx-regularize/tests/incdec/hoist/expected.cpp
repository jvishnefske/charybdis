#include "charybdis.hpp"
#include <cstdio>

// Compound assignments whose right operand has side effects: it is
// evaluated first into a constant, as C++17 sequences it before the left.
int calls = 0;

int next_cost() {
  calls = calls + 1;
  return calls * 3;
}

long total = 0;

long add_to_total(long x) {
  total = total + 1000; // the call also writes the left operand
  return x;
}

int main() {
  long sum = 0;
  const std::int32_t t1 = next_cost();
  sum = sum + t1;
  const std::int32_t t2 = next_cost();
  sum = sum - t2;
  const std::int32_t t3 = next_cost();
  sum = sum * t3;
  // The right operand writes the left operand: it still runs first.
  const std::int64_t t4 = add_to_total(7);
  total = total + t4;
  // The right operand's own increments are moved out of the statement.
  int prices[4] = {10, 20, 30, 40};
  int k = 0;
  long bill = 0;
  bill = bill + prices[k];
  k = k + 1;
  bill = bill + (prices[k] * 2);
  k = k + 1;
  // A narrow right operand keeps its type.
  short delta = -2;
  int base = 7;
  base = base + delta;
  std::printf("%ld %d %ld %ld %d %d\n", sum, calls, total, bill, k, base);
  return 0;
}
