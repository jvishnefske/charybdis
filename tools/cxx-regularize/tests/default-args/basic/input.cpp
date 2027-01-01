#include <cstdio>
#include <string>

namespace cfg {
constexpr int kBase = 10;
enum class Mode { Plain, Fancy };
} // namespace cfg

static void show(int v, int base = cfg::kBase, cfg::Mode m = cfg::Mode::Plain);

static void show(int v, int base, cfg::Mode m) {
  if (m == cfg::Mode::Fancy) {
    std::printf("[%d/%d]\n", v, base);
  } else {
    std::printf("%d/%d\n", v, base);
  }
}

int scale(int x, int k = 2 * 3 + 1) { return x * k; }

struct Counter {
  int n = 0;
  void bump(int by = 1) { n += by; }
};

std::string greet(const std::string &who, const std::string &how = "hello") { return how + ", " + who; }

template <class T> T twice(T x) { scale(1); return x + x; }

int main() {
  show(1);
  show(2, 16);
  show(3, 8, cfg::Mode::Fancy);
  std::printf("%d %d\n", scale(4), scale(4, 5));
  Counter c;
  c.bump();
  c.bump(3);
  std::printf("%d\n", c.n);
  std::printf("%s\n", greet("bob").c_str());
  std::printf("%d %ld\n", twice(2), twice(3L));
  return 0;
}
