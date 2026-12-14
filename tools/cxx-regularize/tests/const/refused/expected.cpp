#include <cstdio>
#include <functional>
#include <string>
#include <vector>

// Locals and parameters kept as they are, each for its own reason.
struct Shape {
  virtual ~Shape() = default;
  virtual int area(int &scale) { return scale * 2; }
};

template <class T> T twice(T &x) { return x + x; }

static int read_only(int &x) { return x + 1; }

static int via_pointer(int &x) {
  const int *p = &x;
  return *p;
}

static std::string make(const std::string &s) { return s; }

int main() {
  int captured = 4;
  auto add = [&](int y) { return captured + y; };
  int typed = 3;
  decltype(typed) other = 9;
  other += 1;
  int a = 1, b = 2;
  b += a;
  int pointed = 6;
  int *pp = &pointed;
  const std::string s = "abc";
  const std::string m = make(s);
  int (*fp)(int &) = read_only;
  int t = 10;
  int u = 11;
  Shape sh;
  std::vector<int> v = {1, 2};
  for (int &x : v) {
    std::printf("%d ", x);
  }
  std::printf("%d %d %d %d %s %d %d %d %d\n", add(1), other, b, *pp, m.c_str(), fp(t), twice(u), sh.area(u),
              via_pointer(u));
  return 0;
}
