#include <iostream>

// A sieve of Eratosthenes with a heap-allocated table, and a digit sum.
int digit_sum(int n) {
  int s = 0;
  while (n > 0) {
    s += n % 10;
    n /= 10;
  }
  return s;
}

int main() {
  const int limit = 60;
  bool *composite = new bool[limit + 1];
  for (int i = 0; i <= limit; ++i) {
    composite[i] = false;
  }
  int count = 0;
  for (int p = 2; p <= limit; ++p) {
    if (composite[p]) {
      continue;
    }
    count++;
    std::cout << p << " ";
    for (int m = p * p; m <= limit; m += p) {
      composite[m] = true;
    }
  }
  std::cout << "\n" << count << " primes, digit sum of the limit " << digit_sum(limit) << std::endl;
  delete[] composite;
  return 0;
}
