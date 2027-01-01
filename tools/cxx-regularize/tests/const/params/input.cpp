#include <cstdio>
#include <string>
#include <vector>

// Functions that take what they only read by non-const reference.
struct Stats {
  long total;
  int count;
};

static long total(std::vector<long> &values);

static long total(std::vector<long> &values) {
  long t = 0;
  for (long v : values) {
    t += v;
  }
  return t;
}

static double mean(Stats &s) { return static_cast<double>(s.total) / s.count; }

static void fill(std::vector<long> &out, int n) {
  for (int i = 1; i <= n; ++i) {
    out.push_back(i * 10L);
  }
}

static void report(std::string &name, Stats &s, int &width) {
  std::printf("%-*s %ld/%d = %.2f\n", width, name.c_str(), s.total, s.count, mean(s));
}

static void bump(int &counter) { ++counter; }

int main() {
  std::vector<long> v;
  fill(v, 5);
  Stats s{total(v), static_cast<int>(v.size())};
  std::string name = "values";
  int width = 8;
  int calls = 0;
  report(name, s, width);
  bump(calls);
  bump(calls);
  std::printf("%d\n", calls);
  return 0;
}
