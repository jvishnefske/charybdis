#include <cstdio>
#include <vector>

// A unit of a larger program: the rest of the program is not visible, so
// it may abort and lose what printf buffers. Nothing is rewritten.
void report(const std::vector<int> &v) {
  printf("%zu values\n", v.size());
  for (int x : v) {
    printf("  %d\n", x);
  }
}
