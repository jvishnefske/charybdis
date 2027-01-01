#include <cstdio>
#include <map>
#include <string>

// Aliases in a namespace, used qualified, and aliases local to a function.
namespace inv {
struct Part {
  int id;
  long weight;
};
using Weight = long;
using Catalog = std::map<int, Part>;
} // namespace inv

static inv::Weight heaviest(const inv::Catalog &c) {
  inv::Weight w = 0;
  for (const auto &kv : c) {
    if (kv.second.weight > w) {
      w = kv.second.weight;
    }
  }
  return w;
}

int main() {
  using Count = unsigned short;
  typedef inv::Part P;
  inv::Catalog cat;
  cat[1] = P{1, 250};
  cat[2] = P{2, 900};
  cat[7] = inv::Part{7, 40};
  Count n = 0;
  for (const auto &kv : cat) {
    if (kv.second.weight > 100) {
      ++n;
    }
  }
  std::printf("%ld %u\n", heaviest(cat), static_cast<unsigned>(n));
  return 0;
}
