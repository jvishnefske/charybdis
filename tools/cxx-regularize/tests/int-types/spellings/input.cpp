#include <cstdio>
#include <vector>

// Every place a type is spelled: template arguments, casts, sizeof, new,
// multi-keyword spellings, function types and templates.
template <typename T> T largest(const std::vector<T> &v) {
  T best = v[0];
  for (unsigned int i = 1; i < v.size(); ++i) {
    if (v[i] > best) {
      best = v[i];
    }
  }
  return best;
}

struct Point {
  short int x;
  long int y;
  unsigned long int tag;
};

int main(int argc, char **argv) {
  (void)argv;
  std::vector<int> v = {3, 9, 2};
  std::vector<unsigned long> w = {7UL, 1UL};
  int *heap = new int(41);
  *heap += 1;
  Point p = {static_cast<short>(1), long(2), (unsigned long)3};
  std::printf("%d %lu %zu %d %d %ld %lu %d\n", largest(v), largest(w), sizeof(long), *heap, p.x, p.y, p.tag,
              argc);
  delete heap;
  return 0;
}
