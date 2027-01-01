#include "charybdis.hpp"
#include <cstddef>
#include <cstdio>
#include <vector>

// Mixed operand types: the usual arithmetic conversions pick the type, and
// the rewrite writes the conversion out. -1 < 1u is false in C++.
long average(const std::vector<int> &v) {
  long total = 0;
  for (std::size_t i = 0; i < v.size(); i = cb::wrapping_add(i, 1UZ)) {
    total = cb::add(total, static_cast<std::int64_t>(v[i]));
  }
  return v.empty() ? 0 : cb::div(total, static_cast<long>(v.size()));
}

int main() {
  int minus = -1;
  unsigned one = 1;
  std::printf("%d %d\n", static_cast<std::uint32_t>(minus) < one, minus < static_cast<int>(one));
  long wide = 5000000000L;
  int narrow = 3;
  std::printf("%ld %d\n", cb::mul(wide, static_cast<std::int64_t>(narrow)), static_cast<std::int64_t>(narrow) > wide);
  std::vector<int> v = {4, 8, 15, 16, 23, 42};
  std::size_t n = v.size();
  std::printf("%ld %zu %d\n", average(v), cb::wrapping_add(cb::wrapping_mul(n, 2UZ), 1UZ), n == 6);
  // A pointer difference is not integer arithmetic: it stays.
  const int *first = &v[1];
  const int *last = &v[4];
  std::printf("%ld\n", last - first);
  char c = 'A';
  std::printf("%d %d\n", cb::add(static_cast<std::int32_t>(c), 1), static_cast<std::int32_t>(c) == 65);
  return 0;
}
