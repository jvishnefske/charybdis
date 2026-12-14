// expect: R-CXX-UNSUPPORTED
// why: a user namespace has no image yet (modules are roadmap), so the importer reports it rather than guess.
#include "charybdis.hpp"

namespace geo {

std::int32_t area(std::int32_t w, std::int32_t h);

std::int32_t area(std::int32_t w, std::int32_t h) {
  return cb::mul(w, h);
}

} // namespace geo

int main() {
  cb::println(geo::area(2, 3));
  return 0;
}
