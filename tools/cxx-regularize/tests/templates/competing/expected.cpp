#include "charybdis.hpp"
// Where a constraint could change which template is chosen, or be seen,
// the template stays as it is.
#include <cstdio>

// Two templates of the same name: a constraint on one would make it more
// constrained than the other.
template <typename T> T pickOf(T a) { return a; }
template <typename T> T pickOf(T a, T b) { return a < b ? a : b; }

// An explicit specialization.
template <typename T> int width(T) { return 0; }
template <> int width<long>(long) { return 64; }

// Prints its own signature.
template <typename T> void who(T v) { std::printf("%s %d\n", __PRETTY_FUNCTION__, static_cast<int>(v)); }

// Never instantiated: nothing to show it is only used with integers.
template <typename T> T unusedTpl(T v) { return v; }

// Tested in a requires-expression, where an ambiguous call is false.
template <typename T> T ident(T v) { return v; }
template <cb::Integer T> bool callable(T v) {
  if constexpr (requires { ident(v); }) {
    return true;
  }
  return false;
}

// A non-template of the same name does not compete through constraints:
// it wins or loses the same way. The losing deduction (T = double) leaves
// no specialization behind.
double halfOf(double d) { return d / 2; }
template <cb::Integer T> T halfOf(T v) { return v / 2; }

int main() {
  std::printf("%d %d\n", pickOf(3), pickOf(4, 2));
  std::printf("%d %d\n", width(1), width(2L));
  who(5);
  std::printf("%d %d\n", ident(6), callable(7) ? 1 : 0);
  std::printf("%.1f %d\n", halfOf(3.0), halfOf(9));
  return 0;
}
