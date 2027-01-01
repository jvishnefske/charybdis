// expect: R-CXX-UNSUPPORTED
// why: a static_assert declaration is a construct the subset does not map, so the importer reports it rather than guess.
#include "charybdis.hpp"

static_assert(sizeof(std::int32_t) == 4UZ);

int main() {
  cb::println(4);
  return 0;
}
