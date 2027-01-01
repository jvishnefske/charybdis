#include "charybdis.hpp"
#include <numeric>

// A file another pass already moved to the runtime: its helpers abort only
// where the original was undefined, so they do not keep printf; the
// headers charybdis.hpp provides go.
std::int32_t total(const std::vector<std::int32_t> &v) {
  std::int32_t s = 0;
  for (const std::int32_t x : v) {
    s = cb::add(s, x);
  }
  return s;
}

int main() {
  const std::vector<std::int32_t> v = {3, -1, 4};
  {
    const std::int32_t t0 = total(v);
    cb::print("total ");
    cb::println(t0);
  }
  {
    const std::int32_t t1 = std::accumulate(v.begin(), v.end(), 0);
    cb::print("accumulate ");
    cb::println(t1);
  }
  return 0;
}
