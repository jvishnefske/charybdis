// Without whole-program knowledge, overloads with external linkage may be
// called by name from other translation units: kept. Internal ones are
// renamed.
#include <cstdint>

std::int32_t wrap(std::int32_t v) { return v; }
std::int64_t wrap(std::int64_t v) { return v; }

namespace {
std::uint8_t low_u16(std::uint16_t v) { return static_cast<std::uint8_t>(v); }
std::uint8_t low_u32(std::uint32_t v) { return static_cast<std::uint8_t>(v); }
} // namespace

std::int64_t api(std::int64_t x) { return wrap(x) + wrap(1) + low_u16(std::uint16_t{2}) + low_u32(3U); }
