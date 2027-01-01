#include "charybdis.hpp"

// MIN % -1 aborts in Rust (and is undefined in plain C++); cb::rem aborts.

int main() {
  const std::int64_t min = std::numeric_limits<std::int64_t>::min();
  cb::println(cb::rem(min, 3L));
  cb::println(cb::rem(min, -1L));
  return 0;
}
