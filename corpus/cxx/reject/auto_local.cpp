// expect: R-CXX-AUTO
// why: `auto` leaves the type unspelled; every local in the subset names its type (here std::size_t).
#include "charybdis.hpp"

int main() {
  const std::vector<std::int32_t> v = std::vector<std::int32_t>{1, 2, 3};
  const auto n = v.size();
  cb::println(n);
  return 0;
}
