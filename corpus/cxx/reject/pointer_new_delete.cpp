// expect: R-CXX-POINTER
// why: new and delete manage memory by hand; the subset owns heap values through std::unique_ptr or containers.
#include "charybdis.hpp"

int main() {
  std::int32_t* p = new std::int32_t{7};
  cb::println(*p);
  delete p;
  return 0;
}
