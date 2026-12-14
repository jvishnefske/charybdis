// The new names must be fresh: a group whose new name is already spelled
// somewhere in the translation unit is refused, and so is a group whose
// overloads would get the same name.
#include <cstdio>

static int fmt(int v) { return v + 1; }
static int fmt(long v) { return static_cast<int>(v) + 2; }

// Spells one of the names fmt's overloads would get.
static int fmt_i32 = 40;

namespace a {
struct Id {
  int v;
};
} // namespace a
namespace b {
struct Id {
  int v;
};
} // namespace b

// Both would be key_cref_Id.
static int key(const a::Id &i) { return i.v; }
static int key(const b::Id &i) { return -i.v; }

// A fresh family next to them is renamed.
static int sq_i32(int v) { return v * v; }
static long sq_i64(long v) { return v * v; }

int main() {
  std::printf("%d %d %d\n", fmt(1), fmt(2L), fmt_i32);
  std::printf("%d %d\n", key(a::Id{3}), key(b::Id{4}));
  std::printf("%d %ld\n", sq_i32(5), sq_i64(6L));
  return 0;
}
