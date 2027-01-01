#include <array>
#include <cstdio>
#include <string>
#include <vector>

// Locals computed once and only read afterwards become const; the ones
// that change stay as they are.
enum Level { Low, Mid, High };

static int scale(int x, int f) { return x * f; }

static void show(const std::string &label, long v) { std::printf("%s: %ld\n", label.c_str(), v); }

int main() {
  const std::vector<int> data = {4, 8, 15, 16, 23, 42};
  const std::array<int, 3> weights = {1, 2, 3};
  const std::string title = "report";
  const int factor = 3;
  const unsigned long n = data.size();
  const bool verbose = n > 3;
  const Level level = verbose ? High : Low;
  long sum = 0;
  for (unsigned long i = 0; i < n; ++i) {
    sum += scale(data[i], factor);
  }
  int best = data[0];
  for (int x : data) {
    if (x > best) {
      best = x;
    }
  }
  int weighted = 0;
  for (const int &w : weights) {
    weighted += w * data.front();
  }
  const std::string header = title + "/" + std::to_string(n);
  show(header, sum);
  const int first = data.at(0);
  const int last = data.back();
  const char tag = title[0];
  std::printf("%d %d %d %d %d %c %zu\n", best, weighted, first, last, level == High ? 1 : 0, tag, title.size());
  return 0;
}
