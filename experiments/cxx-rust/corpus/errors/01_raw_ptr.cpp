#include "slice_rt.hpp"
int main() {
  std::int32_t x = 1;
  std::int32_t* p = &x;
  slice_rt::println(*p);
  return 0;
}
