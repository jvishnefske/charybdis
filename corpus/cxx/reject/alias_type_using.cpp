// expect: R-CXX-ALIAS-TYPE
// why: a `using` alias of a non-variant type gives it a second name; the image has one spelling per type.
#include "charybdis.hpp"

using Scores = std::vector<std::int32_t>;

int main() {
  const Scores s = Scores{7, 8};
  cb::println(s.size());
  return 0;
}
