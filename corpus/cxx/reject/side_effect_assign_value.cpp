// expect: R-CXX-SIDE-EFFECT
// why: an assignment used as a value hides a mutation inside an initialiser; in Rust it has type ().
#include "charybdis.hpp"

int main() {
  std::int32_t b = 0;
  const std::int32_t a = (b = 7);
  cb::println(a);
  cb::println(b);
  return 0;
}
