// expect: R-CXX-REF-FIELD
// why: a struct field that is a reference outlives nothing the subset can check; fields own their values.
#include "charybdis.hpp"

struct Holder {
  const std::int32_t& r;
};

int main() {
  const std::int32_t x = 11;
  const Holder h = Holder{.r = x};
  cb::println(h.r);
  return 0;
}
