#include "slice_rt.hpp"
int main() {
  goto done;
done:
  slice_rt::println(std::int32_t{0});
  return 0;
}
