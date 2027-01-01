#include <cstdio>

// Minimum and maximum of a table, reported through out parameters; the
// accumulator is read and written through the pointer.
void minmax(const int *values, int n, int *lo, int *hi) {
  *lo = values[0];
  *hi = values[0];
  for (int i = 1; i < n; ++i) {
    if (values[i] < *lo) {
      *lo = values[i];
    }
    if (values[i] > *hi) {
      *hi = values[i];
    }
  }
}

void accumulate(long *total, int x) { *total += x; }

void bump(int *counter) { ++*counter; }

int main() {
  int table[6] = {4, -2, 9, 7, 0, 3};
  int lo = 0;
  int hi = 0;
  minmax(table, 6, &lo, &hi);
  long total = 0;
  int calls = 0;
  for (int i = 0; i < 6; ++i) {
    accumulate(&total, table[i]);
    bump(&calls);
  }
  std::printf("%d %d %ld %d\n", lo, hi, total, calls);
  return hi - lo == 11 ? 0 : 1;
}
