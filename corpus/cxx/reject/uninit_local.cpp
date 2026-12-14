// expect: R-CXX-UNINIT
// why: a local declared without an initialiser could be read before it is written; every variable is initialised at its declaration.
#include "charybdis.hpp"

int main() {
  std::int32_t x;
  x = 5;
  cb::println(x);
  return 0;
}
