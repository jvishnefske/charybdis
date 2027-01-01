// expect: R-CXX-INCLUDE
// why: a program of the subset includes charybdis.hpp and nothing else; a second #include is outside S.
#include "charybdis.hpp"
#include <cstdio>

int main() {
  cb::println("one header too many");
  return 0;
}
