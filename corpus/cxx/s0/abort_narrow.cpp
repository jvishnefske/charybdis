#include "charybdis.hpp"

// cb::narrow aborts when the value does not fit the target type (Rust:
// T::try_from(x).unwrap()), where static_cast would wrap.

int main() {
  const std::int32_t v = 300;
  cb::println(static_cast<std::uint8_t>(v));
  cb::println(cb::narrow<std::uint16_t>(v));
  cb::println(cb::narrow<std::uint8_t>(v));
  return 0;
}
