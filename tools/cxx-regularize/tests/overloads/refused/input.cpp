// Overload families the pass leaves alone, each with the reason.
#include <cstdio>

#define TWICE(x) dbl(x)

// A function template of the same name competes.
static int pick(int a) { return a; }
template <typename T> T pick(T a, T b) { return a < b ? a : b; }

// An overload prints its own name.
static void trace(int v) { std::printf("%s %d\n", __func__, v); }
static void trace(long v) { std::printf("long %ld\n", v); }

// Called from a template with a dependent argument: which overload is
// chosen is only known per instantiation.
static int norm(int v) { return v < 0 ? -v : v; }
static long norm(long v) { return v < 0 ? -v : v; }
template <typename T> T normed(T v) { return norm(v); }

// Called through a macro.
static int dbl(int v) { return v * 2; }
static long dbl(long v) { return v * 2; }

// Named by a using-declaration.
namespace util {
static int half(int v) { return v / 2; }
static long half(long v) { return v / 2; }
} // namespace util
using util::half;

// A parameter type without a code in the name scheme.
static int apply(int (*f)(int), int v) { return f(v); }
static int apply(int v) { return v; }

// Methods are out of scope (not reported).
struct Acc {
  int total = 0;
  void add(int v) { total += v; }
  void add(long v) { total += static_cast<int>(v); }
};

int main() {
  std::printf("%d %ld\n", pick(4), pick(3L, 8L));
  trace(1);
  trace(2L);
  std::printf("%d %ld\n", normed(-3), normed(-4L));
  std::printf("%d %ld\n", TWICE(5), dbl(6L));
  std::printf("%d %ld\n", half(9), half(11L));
  std::printf("%d %d\n", apply(dbl, 7), apply(8));
  Acc a;
  a.add(1);
  a.add(2L);
  std::printf("%d\n", a.total);
  return 0;
}
