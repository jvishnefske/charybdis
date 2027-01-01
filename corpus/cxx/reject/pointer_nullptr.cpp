// expect: R-CXX-POINTER
// why: a nullable pointer compared with nullptr is a raw pointer; the subset uses std::optional.
#include "charybdis.hpp"

std::int32_t present(const std::int32_t* p);

std::int32_t present(const std::int32_t* p) {
  if (p == nullptr) {
    return 0;
  }
  return 1;
}

int main() {
  cb::println(present(nullptr));
  return 0;
}
