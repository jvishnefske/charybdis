#include "charybdis.hpp"
#include <cstdio>
#include <vector>

// Every place a type is spelled: template arguments, casts, sizeof, new,
// multi-keyword spellings, function types and templates.
template <typename T> T largest(const std::vector<T> &v) {
  T best = v[0];
  for (std::uint32_t i = 1; i < v.size(); ++i) {
    if (v[i] > best) {
      best = v[i];
    }
  }
  return best;
}

struct Point {
  std::int16_t x;
  std::int64_t y;
  std::uint64_t tag;
};

int main(std::int32_t argc, char **argv) {
  (void)argv;
  std::vector<std::int32_t> v = {3, 9, 2};
  std::vector<std::uint64_t> w = {7UL, 1UL};
  std::int32_t *heap = new std::int32_t(41);
  *heap += 1;
  Point p = {static_cast<std::int16_t>(1), std::int64_t(2), (std::uint64_t)3};
  std::printf("%d %lu %zu %d %d %ld %lu %d\n", largest(v), largest(w), sizeof(std::int64_t), *heap, p.x, p.y, p.tag,
              argc);
  delete heap;
  return 0;
}
