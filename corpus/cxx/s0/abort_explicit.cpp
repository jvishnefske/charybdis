#include "charybdis.hpp"

// cb::abort() ends the program with SIGABRT, after the flushed output.

void check(bool ok, std::string_view what);

void check(bool ok, std::string_view what) {
  cb::print("check ");
  cb::println(what);
  if (!ok) {
    cb::abort();
  }
}

int main() {
  check(true, "first");
  check(cb::add(2, 2) == 4, "second");
  check(cb::rem(7, 2) == 0, "third");
  cb::println("not reached");
  return 0;
}
