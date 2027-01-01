// expect: R-CXX-CLASS
// why: a virtual member function means dynamic dispatch through a vtable, which the subset does not map.
#include "charybdis.hpp"

struct Square {
  Square(std::int32_t side) : side(side) {}
  virtual std::int32_t area() const;
  std::int32_t side;
};

std::int32_t Square::area() const {
  return cb::mul(this->side, this->side);
}

int main() {
  const Square s = Square(4);
  cb::println(s.area());
  return 0;
}
