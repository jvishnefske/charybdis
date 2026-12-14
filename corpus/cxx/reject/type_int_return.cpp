// expect: R-CXX-TYPE
// why: only main may return `int`; any other function returning int has a platform-chosen width.
#include "charybdis.hpp"

int answer();

int answer() {
  return 42;
}

int main() {
  cb::println(answer());
  return 0;
}
