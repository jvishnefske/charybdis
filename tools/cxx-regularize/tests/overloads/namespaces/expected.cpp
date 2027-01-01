// Overloads inside a namespace, called qualified and unqualified, through
// function pointers, from each other and from a template body where the
// call does not depend on the template arguments.
#include <cstddef>
#include <cstdio>

namespace num {

enum class Sign { Neg, Zero, Pos };

static Sign sign_i32(int v) { return v < 0 ? Sign::Neg : (v == 0 ? Sign::Zero : Sign::Pos); }
static Sign sign_i64(long v) { return v < 0 ? Sign::Neg : (v == 0 ? Sign::Zero : Sign::Pos); }

static const char *name_Sign(Sign s) { return s == Sign::Neg ? "neg" : (s == Sign::Zero ? "zero" : "pos"); }
static const char *name_bool(bool b) { return b ? "yes" : "no"; }

static std::size_t count_cptr_i32_usize(const int *p, std::size_t n) {
  std::size_t c = 0;
  for (std::size_t i = 0; i < n; ++i) {
    c += p[i] > 0 ? 1 : 0;
  }
  return c;
}
static std::size_t count_u64(unsigned long bits) {
  std::size_t c = 0;
  for (; bits != 0; bits >>= 1) {
    c += bits & 1;
  }
  return c;
}
static std::size_t count_ref_i32(int &v) {
  v += 1;
  return static_cast<std::size_t>(v);
}

} // namespace num

template <typename T> void describe(T v) {
  // Not dependent: bound here once, to name(bool).
  std::printf("%s ", num::name_bool(true));
  std::printf("%d\n", static_cast<int>(v));
}

int main() {
  using num::Sign;
  std::printf("%s %s\n", num::name_Sign(num::sign_i32(-4)), num::name_Sign(num::sign_i64(9L)));
  std::printf("%s\n", num::name_bool(num::sign_i32(0) == Sign::Zero));
  const int vals[4] = {3, -1, 4, 0};
  std::printf("%zu %zu\n", num::count_cptr_i32_usize(vals, 4), num::count_u64(0xF0UL));
  int k = 6;
  std::printf("%zu %d\n", num::count_ref_i32(k), k);
  Sign (*fs)(long) = &num::sign_i64;
  Sign (*gs)(int) = num::sign_i32;
  std::printf("%s %s\n", num::name_Sign(fs(-1L)), num::name_Sign(gs(1)));
  describe(5);
  describe(6L);
  return 0;
}
