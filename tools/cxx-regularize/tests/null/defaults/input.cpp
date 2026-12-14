#include <cstdio>

// Optional settings passed by address, nullptr meaning "use the default".
int clampTo(int v, const int *limit) {
  int hi = limit == nullptr ? 100 : *limit;
  if (v > hi) {
    return hi;
  }
  return v;
}

long scaled(long v, const long *factor) {
  if (!factor) {
    return v;
  }
  long f = *factor;
  std::printf("scaling by %ld\n", f);
  return v * f;
}

enum class Mode { Fast = 1, Safe = 2 };

int run(const Mode *mode) {
  if (mode != nullptr && *mode == Mode::Fast) {
    return 1;
  }
  return 2;
}

int main() {
  int cap = 42;
  long two = 2;
  Mode m = Mode::Fast;
  std::printf("%d %d\n", clampTo(500, &cap), clampTo(500, nullptr));
  std::printf("%ld %ld\n", scaled(21, &two), scaled(21, nullptr));
  std::printf("%d %d\n", run(&m), run(nullptr));
  return 0;
}
