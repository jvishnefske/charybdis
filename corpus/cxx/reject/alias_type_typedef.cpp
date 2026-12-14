// expect: R-CXX-ALIAS-TYPE
// why: a typedef gives a type a second name; the image has one spelling per type.
#include "charybdis.hpp"

typedef std::int32_t Meters;

int main() {
  const Meters d = 5;
  cb::println(cb::mul(d, 2));
  return 0;
}
