// expect: R-CORE-USE-AFTER-MOVE
// why: (S1) a vector is read after std::move gave it away; in Rust the moved variable cannot be mentioned again.
#include "charybdis.hpp"

int main() {
  std::vector<std::int32_t> v = std::vector<std::int32_t>{1, 2, 3};
  const std::vector<std::int32_t> w = std::move(v);
  cb::println(w.size());
  cb::println(v.size());
  return 0;
}
