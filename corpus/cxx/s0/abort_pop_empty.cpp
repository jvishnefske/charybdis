#include "charybdis.hpp"

// pop_back on an empty vector aborts (Rust: v.pop().unwrap() on None).

int main() {
  std::vector<std::uint8_t> v = std::vector<std::uint8_t>{std::uint8_t{1}, std::uint8_t{2}};
  for (const std::int32_t i : cb::range(0, 5)) {
    cb::print(i);
    cb::print(": ");
    cb::println(v.size());
    v.pop_back();
  }
  cb::println("not reached");
  return 0;
}
