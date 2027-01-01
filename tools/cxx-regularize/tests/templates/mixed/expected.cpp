#include "charybdis.hpp"
// Parameters instantiated with something other than an integer stay
// unconstrained, one by one; member templates, class templates, generic
// lambdas and abbreviated templates are out of scope.
#include <cstdio>

// T is only ever an integer, U is also a double.
template <cb::Integer T, typename U> T scaled(T a, U f) { return static_cast<T>(a * f); }

// bool and char are not cb::Integer.
template <typename T> int asInt(T v) { return static_cast<int>(v); }
template <typename T> int code(T c) { return static_cast<int>(c) - 'a'; }

struct Acc {
  long total = 0;
  template <typename T> void add(T v) { total += v; }
};

template <typename T> struct Pair {
  T a;
  T b;
};

int twiceOf(auto v) { return static_cast<int>(v) * 2; }

int main() {
  std::printf("%d %ld\n", scaled(3, 2), scaled(4L, 2.5));
  std::printf("%d %d\n", asInt(true), asInt(7));
  std::printf("%d\n", code('c'));
  Acc acc;
  acc.add(3);
  acc.add(4L);
  Pair<int> p{1, 2};
  auto sum = [](auto x, auto y) { return x + y; };
  std::printf("%ld %d %d %d\n", acc.total, p.a + p.b, sum(3, 4), twiceOf(5));
  return 0;
}
