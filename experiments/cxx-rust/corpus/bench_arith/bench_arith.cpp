#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <chrono>

static inline std::int32_t checked_add(std::int32_t a, std::int32_t b) {
  std::int32_t out = 0;
  if (__builtin_add_overflow(a, b, &out)) std::abort();
  return out;
}
static inline std::int32_t wrapping_add(std::int32_t a, std::int32_t b) {
  return static_cast<std::int32_t>(static_cast<std::uint32_t>(a) + static_cast<std::uint32_t>(b));
}

int main() {
  const std::int64_t N = 200000000LL;
  volatile std::int32_t step = 3;
  std::int32_t s = step;

  auto t0 = std::chrono::steady_clock::now();
  std::int32_t acc1 = 0;
  for (std::int64_t i = 0; i < N; ++i) {
    acc1 = (acc1 + s) & 0x3fffffff;
  }
  auto t1 = std::chrono::steady_clock::now();

  std::int32_t acc2 = 0;
  for (std::int64_t i = 0; i < N; ++i) {
    acc2 = checked_add(acc2, s) & 0x3fffffff;
  }
  auto t2 = std::chrono::steady_clock::now();

  std::int32_t acc3 = 0;
  for (std::int64_t i = 0; i < N; ++i) {
    acc3 = wrapping_add(acc3, s) & 0x3fffffff;
  }
  auto t3 = std::chrono::steady_clock::now();

  auto ms1 = std::chrono::duration_cast<std::chrono::milliseconds>(t1 - t0).count();
  auto ms2 = std::chrono::duration_cast<std::chrono::milliseconds>(t2 - t1).count();
  auto ms3 = std::chrono::duration_cast<std::chrono::milliseconds>(t3 - t2).count();
  std::printf("cpp_raw_ms=%lld cpp_checked_ms=%lld cpp_wrapping_ms=%lld acc=%d,%d,%d\n",
              static_cast<long long>(ms1), static_cast<long long>(ms2), static_cast<long long>(ms3),
              acc1, acc2, acc3);
  return 0;
}
