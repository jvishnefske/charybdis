// expect: R-CXX-REF-RETURN
// why: a function returning a reference needs a lifetime the subset cannot express yet.
#include "charybdis.hpp"

const std::int32_t& first(const std::vector<std::int32_t>& v);

const std::int32_t& first(const std::vector<std::int32_t>& v) {
  return v[0];
}

int main() {
  const std::vector<std::int32_t> v = std::vector<std::int32_t>{8, 9};
  const std::int32_t x = first(v);
  cb::println(x);
  return 0;
}
