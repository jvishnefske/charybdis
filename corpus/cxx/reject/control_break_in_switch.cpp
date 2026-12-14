// expect: R-CXX-CONTROL
// why: a break inside a switch arm that is not the arm's last statement leaves the switch in C++ but would leave the loop in Rust.
#include "charybdis.hpp"

int main() {
  std::int32_t i = 0;
  while (i < 6) {
    switch (i) {
      case 3: {
        if (i == 3) {
          break;
        }
        cb::println("never");
        break;
      }
      default: {
        cb::println(i);
        break;
      }
    }
    i = cb::add(i, 1);
  }
  return 0;
}
