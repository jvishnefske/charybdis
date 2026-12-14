// expect: R-CORE-FOR-MUT
// why: the body of a range-for may push_back onto the vector it iterates, which would invalidate the iterators (the branch is not taken at run time).
#include "charybdis.hpp"

int main() {
  std::vector<std::int32_t> v = std::vector<std::int32_t>{1, 2, 3};
  for (const std::int32_t x : v) {
    if (x > 100) {
      v.push_back(x);
    }
    cb::println(x);
  }
  return 0;
}
