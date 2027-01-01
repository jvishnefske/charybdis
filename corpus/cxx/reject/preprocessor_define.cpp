// expect: R-CXX-PREPROCESSOR
// why: a macro other than the header's is text substitution the image cannot express; the subset uses constexpr.
#include "charybdis.hpp"

#define LIMIT 3

int main() {
  for (const std::int32_t i : cb::range(0, LIMIT)) {
    cb::println(i);
  }
  return 0;
}
