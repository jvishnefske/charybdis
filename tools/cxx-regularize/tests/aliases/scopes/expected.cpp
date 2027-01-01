#include "charybdis.hpp"
#include <cstdio>
#include <map>
#include <string>

// Aliases in a namespace, used qualified, and aliases local to a function.
namespace inv {
struct Part {
  int id;
  long weight;
};
} // namespace inv

static std::int64_t heaviest(const std::map<std::int32_t, inv::Part> &c) {
  std::int64_t w = 0;
  for (const auto &kv : c) {
    if (kv.second.weight > w) {
      w = kv.second.weight;
    }
  }
  return w;
}

int main() {
  std::map<std::int32_t, inv::Part> cat;
  cat[1] = inv::Part{1, 250};
  cat[2] = inv::Part{2, 900};
  cat[7] = inv::Part{7, 40};
  std::uint16_t n = 0;
  for (const auto &kv : cat) {
    if (kv.second.weight > 100) {
      ++n;
    }
  }
  std::printf("%ld %u\n", heaviest(cat), static_cast<unsigned>(n));
  return 0;
}
