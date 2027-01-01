#pragma once
#include <array>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <vector>

namespace slice_rt {
inline void println(std::int32_t v) {
  std::printf("%d\n", v);
  std::fflush(stdout);
}
inline void println(std::int64_t v) {
  std::printf("%lld\n", static_cast<long long>(v));
  std::fflush(stdout);
}
inline void println(std::uint32_t v) {
  std::printf("%u\n", v);
  std::fflush(stdout);
}
inline void println(std::uint64_t v) {
  std::printf("%llu\n", static_cast<unsigned long long>(v));
  std::fflush(stdout);
}
inline void println(bool v) {
  std::printf("%s\n", v ? "true" : "false");
  std::fflush(stdout);
}
}  // namespace slice_rt
