#include "charybdis.hpp"
#include <iostream>

// std::hex changes how every later `std::cout << int` prints, so no cout
// statement of this file is rewritten; printf is not affected.
void dump(int value) { std::cout << value << "\n"; }

int main() {
  dump(255);
  std::cout << std::hex;
  dump(255);
  std::cout << true << " " << 16 << std::endl;
  cb::print("printf still decimal: ");
  cb::println(255);
  return 0;
}
