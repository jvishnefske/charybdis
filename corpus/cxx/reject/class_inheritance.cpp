// expect: R-CXX-CLASS
// why: a struct deriving from another has no image in R (traits are not inheritance).
#include "charybdis.hpp"

struct Base {
  Base(std::int32_t id) : id(id) {}
  std::int32_t id;
};

struct Derived : Base {
  Derived(std::int32_t id, std::int32_t extra) : Base(id), extra(extra) {}
  std::int32_t extra;
};

int main() {
  const Derived d = Derived(1, 2);
  cb::println(d.id);
  cb::println(d.extra);
  return 0;
}
