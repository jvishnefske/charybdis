#include <cstdio>
#include <string>

namespace cfg {
constexpr int kBase = 10;
enum class Mode { Plain, Fancy };
} // namespace cfg

static void show(int v, int base, cfg::Mode m);

static void show(int v, int base, cfg::Mode m) {
  if (m == cfg::Mode::Fancy) {
    std::printf("[%d/%d]\n", v, base);
  } else {
    std::printf("%d/%d\n", v, base);
  }
}

int scale(int x, int k) { return x * k; }

struct Counter {
  int n = 0;
  void bump(int by) { n += by; }
};

std::string greet(const std::string &who, const std::string &how) { return how + ", " + who; }

template <class T> T twice(T x) { scale(1, 2 * 3 + 1); return x + x; }

int main() {
  show(1, cfg::kBase, cfg::Mode::Plain);
  show(2, 16, cfg::Mode::Plain);
  show(3, 8, cfg::Mode::Fancy);
  std::printf("%d %d\n", scale(4, 2 * 3 + 1), scale(4, 5));
  Counter c;
  c.bump(1);
  c.bump(3);
  std::printf("%d\n", c.n);
  std::printf("%s\n", greet("bob", "hello").c_str());
  std::printf("%d %ld\n", twice(2), twice(3L));
  return 0;
}
