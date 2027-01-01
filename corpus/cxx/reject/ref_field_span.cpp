// expect: R-CXX-REF-FIELD
// why: a std::span field is a view stored in a struct, which can dangle; views exist only as parameters and loop variables.
#include "charybdis.hpp"

struct Window {
  std::span<const std::int32_t> s;
};

Window make(std::span<const std::int32_t> s);

Window make(std::span<const std::int32_t> s) {
  return Window{.s = s};
}

int main() {
  const std::vector<std::int32_t> v = std::vector<std::int32_t>{1, 2, 3};
  const Window w = make(v);
  cb::println(w.s.size());
  return 0;
}
