// expect: R-CXX-REF-LOCAL
// why: a reference local bound to a vector element can dangle when the vector changes; references live only as parameters and loop variables.
#include "charybdis.hpp"

int main() {
  const std::vector<std::int32_t> v = std::vector<std::int32_t>{4, 5, 6};
  const std::int32_t& r = v[0];
  cb::println(r);
  return 0;
}
