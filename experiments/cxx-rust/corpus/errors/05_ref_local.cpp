#include "slice_rt.hpp"
int main() {
  std::int32_t x = 5;
  std::int32_t& r = x;
  slice_rt::println(r);
  return 0;
}
