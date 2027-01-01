// expect: R-CXX-REF-FIELD
// why: a std::string_view field is a view stored in a struct; struct fields own their values (std::string).
#include "charybdis.hpp"

struct Name {
  std::string_view text;
};

int main() {
  const Name n = Name{.text = "abc"};
  cb::println(n.text);
  return 0;
}
