// expect: R-CXX-CONTROL
// why: the comma operator sequences two expressions inside one; the subset writes one statement per effect.
#include "charybdis.hpp"

int main() {
  cb::print("a"), cb::println("b");
  return 0;
}
