// Methods: every call is visible, the name is the only one of its class,
// and the method is not virtual.
#include <cstdio>
#include <vector>

namespace stats {
constexpr int kNone = -1;
}

struct Histogram {
  std::vector<int> bins;

  void add(int bin, int count) {
    while (static_cast<int>(bins.size()) <= bin) {
      bins.push_back(0);
    }
    bins[bin] += count;
  }

  int peak(int ifEmpty) const {
    int best = ifEmpty;
    for (int b : bins) {
      best = b > best ? b : best;
    }
    return best;
  }

  static Histogram of(int a, int b, int c) {
    Histogram h;
    h.add(a, 1);
    h.add(b, 1);
    h.add(c, 1);
    return h;
  }
};

struct Base {
  int scale(int f) const { return f * 5; }
};

struct Derived : Base {
  // Hides Base::scale. Derived::scale is refused (a base has a method of
  // the same name); Base::scale is the only one in Base, and a call
  // qualified with Base finds nothing else.
  int scale(int f = 3, int g = 1) const { return f * g; }
};

int main() {
  Histogram h;
  std::printf("%d\n", h.peak(stats::kNone));
  h.add(2, 1);
  h.add(2, 4);
  h.add(0, 1);
  Histogram g = Histogram::of(1, 0, 0);
  Histogram k = Histogram::of(3, 3, 0);
  std::printf("%d %d %d %zu\n", h.peak(stats::kNone), g.peak(0), k.peak(stats::kNone), k.bins.size());
  Derived d;
  std::printf("%d %d\n", d.scale(), d.Base::scale(2));
  return 0;
}
