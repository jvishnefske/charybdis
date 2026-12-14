#include "charybdis.hpp"
#include <cstdio>
#include <vector>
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
  printf("total %d\n", total(v));
  printf("accumulate %d\n", std::accumulate(v.begin(), v.end(), 0));
  return 0;
}
