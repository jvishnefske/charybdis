#include <cstdio>

#define COUNTER int

// What the pass leaves alone: long long (a different type from long),
// a type spelled by a macro, and cv-qualifiers between the keywords.
long long big(long long a) { return a * 3; }

int main() {
  COUNTER n = 4;
  int const unsigned w = 5;
  long long b = big(n);
  std::printf("%lld %u\n", b, w);
  return 0;
}
