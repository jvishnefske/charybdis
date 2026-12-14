#include "charybdis.hpp"
#include <cstdio>

// Optional settings passed by address, nullptr meaning "use the default".
int clampTo(int v, std::optional<std::int32_t> limit) {
  int hi = limit == std::nullopt ? 100 : *limit;
  if (v > hi) {
    return hi;
  }
  return v;
}

long scaled(long v, std::optional<std::int64_t> factor) {
  if (!factor) {
    return v;
  }
  long f = *factor;
  std::printf("scaling by %ld\n", f);
  return v * f;
}

enum class Mode { Fast = 1, Safe = 2 };

int run(std::optional<Mode> mode) {
  if (mode != std::nullopt && *mode == Mode::Fast) {
    return 1;
  }
  return 2;
}

int main() {
  int cap = 42;
  long two = 2;
  Mode m = Mode::Fast;
  std::printf("%d %d\n", clampTo(500, cap), clampTo(500, std::nullopt));
  std::printf("%ld %ld\n", scaled(21, two), scaled(21, std::nullopt));
  std::printf("%d %d\n", run(m), run(std::nullopt));
  return 0;
}
