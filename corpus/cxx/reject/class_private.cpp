// expect: R-CXX-CLASS
// why: a private member has no image in R, where every field of a struct in one module is visible.
#include "charybdis.hpp"

struct Counter {
  Counter(std::int32_t start) : n(start) {}
  std::int32_t get() const;

private:
  std::int32_t n;
};

std::int32_t Counter::get() const {
  return this->n;
}

int main() {
  const Counter c = Counter(3);
  cb::println(c.get());
  return 0;
}
