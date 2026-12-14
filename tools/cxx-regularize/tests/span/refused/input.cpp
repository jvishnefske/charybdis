#include <cstdio>

// What the pass leaves alone.

// Called with memory from new[]: the tool cannot see the length.
int first(const int *p) { return p[0]; }

// Called with an offset pointer: a span of the whole array would start
// elsewhere.
int head(const int *p) { return p[0] + p[1]; }

// Walked by pointer arithmetic, not only subscripted.
int walk(const int *p, int n) {
  int s = 0;
  for (const int *q = p; q < p + n; ++q) {
    s += *q;
  }
  return s + p[0];
}

// The address of an element is taken.
const int *at(const int *p, int i) { return &p[i]; }

// Passed on to a function that keeps its pointer.
int viaWalk(const int *p, int n) { return p[0] + walk(p, n); }

// Called with nullptr.
int orZero(const int *p) { return p == nullptr ? 0 : p[0]; }

int main() {
  int *heap = new int[3];
  heap[0] = 4;
  heap[1] = 5;
  heap[2] = 6;
  int arr[4] = {1, 2, 3, 4};
  int x = first(heap);
  int y = head(arr + 1);
  int z = viaWalk(arr, 4);
  int w = *at(arr, 2);
  int v = orZero(nullptr);
  delete[] heap;
  std::printf("%d %d %d %d %d\n", x, y, z, w, v);
  return 0;
}
