// A unit of a larger program: functions other units may call keep their
// types; a static one may change.
#include <vector>

long sum(std::vector<long> &v) {
  long t = 0;
  for (long x : v) {
    t += x;
  }
  return t;
}

static long first(const std::vector<long> &v) { return v.front(); }

long both(std::vector<long> &v) { return sum(v) + first(v); }
