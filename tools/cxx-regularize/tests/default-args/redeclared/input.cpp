// Defaults on prototypes, on a later redeclaration and on unnamed
// parameters, of every literal kind the pass writes.
#include <cstdio>

namespace geo {
enum Unit { Metre, Foot };
namespace limits {
constexpr long kMaxLen = 1000;
}
} // namespace geo

static long clampLen(long v, long hi = geo::limits::kMaxLen);

static void report(const char *label, long v, geo::Unit u = geo::Metre, bool brief = false, char sep = ':');

static long clampLen(long v, long hi) { return v > hi ? hi : v; }

static void report(const char *label, long v, geo::Unit u, bool brief, char sep) {
  if (brief) {
    std::printf("%ld\n", v);
    return;
  }
  std::printf("%s%c %ld %s\n", label, sep, v, u == geo::Metre ? "m" : "ft");
}

// The default arrives with a second declaration.
static int offset(int base, int delta);
static int offset(int base, int delta = -3);

static int offset(int base, int delta) { return base + delta; }

// An unnamed parameter with a default, and a null pointer default.
static int pick(int a, int = 4 * 2, const int *p = nullptr) { return p != nullptr ? *p : a; }

int main() {
  report("short", clampLen(12));
  report("long", clampLen(5000), geo::Foot);
  report("brief", clampLen(7, 5), geo::Metre, true);
  report("dash", offset(10), geo::Foot, false, '-');
  const int seven = 7;
  std::printf("%d %d %d\n", pick(1), pick(2, 0), pick(3, 0, &seven));
  return offset(3);
}
