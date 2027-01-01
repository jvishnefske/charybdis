// expect: R-CXX-ALIAS-TYPE
// why: `using namespace` makes names resolvable by more than one spelling; the subset qualifies every name.
#include "charybdis.hpp"

using namespace cb;

int main() {
  cb::println(cb::add(40, 2));
  return 0;
}
