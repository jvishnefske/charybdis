#include "slice_rt.hpp"
const std::int32_t& id(const std::int32_t& x) {
  return x;
}
int main() {
  const std::int32_t a = 5;
  slice_rt::println(id(a));
  return 0;
}
