// Defaults the pass leaves alone, each with the reason.
#include <cstdio>

#define WIDTH 8

static int counter = 0;
static int next() { return ++counter; }

constexpr int kStep = 2;

// Calls a function at every call: not a constant.
static int tick(int by = next()) { return by * 10; }

// Names a variable that is not constexpr.
static int bump(int by = counter) { return by + 1; }

// Written with a macro: the macro could mean something else at a call.
static int pad(int w = WIDTH) { return w; }

// kStep is also the name of a parameter below: lookup at a call inside
// that function would find the parameter.
static int stride(int s = kStep) { return s * 3; }
static int scaled(int kStep) { return stride() + kStep; }

// Two functions share the name: an explicit argument could change which
// one a call picks.
static long area(long w, long h = 1) { return w * h; }
static double area(double r) { return r * r * 3; }

// A template: an explicit argument takes part in deduction.
template <typename T> T grow(T v, T by = 1) { return v + by; }

struct Shape {
  int sides;
  // Constructors compete with the implicit copy and move constructors.
  Shape(int n = 4) : sides(n) {}
  // A virtual method's default depends on the static type.
  virtual int corners(int extra = 0) const { return sides + extra; }
  virtual ~Shape() = default;
};

struct Tri : Shape {
  Tri() : Shape(3) {}
  int corners(int extra = 1) const override { return sides + extra; }
};

int main() {
  std::printf("%d %d %d\n", tick(), tick(), bump());
  std::printf("%d %d\n", pad(), scaled(5));
  std::printf("%ld %d\n", area(6L), static_cast<int>(area(1.0)));
  std::printf("%d %ld\n", grow(1), grow(2L, 5L));
  Shape sq;
  Tri t;
  const Shape &s = t;
  std::printf("%d %d %d\n", sq.corners(), t.corners(), s.corners());
  auto add = [](int a, int b = 3) { return a + b; };
  std::printf("%d\n", add(4));
  return 0;
}
