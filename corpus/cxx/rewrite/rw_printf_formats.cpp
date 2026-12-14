// Rewrite target: printf with several conversions. The rewriter must split
// each format string into cb::print calls of the literal pieces and of the
// arguments (%d int32, %u uint32, %ld int64, %zu size_t, %s string, %%),
// spell the argument types as fixed-width types, turn the `const char*`
// into std::string_view and strlen into size(). Exit code 3.
#include <cstddef>
#include <cstdio>
#include <cstring>

int main() {
  int i = -17;
  unsigned u = 4000000000u;
  long l = -9000000000L;
  size_t z = 123456789012UL;
  const char *s = "hello";
  printf("int %d\n", i);
  printf("unsigned %u\n", u);
  printf("long %ld\n", l);
  printf("size %zu\n", z);
  printf("string %s\n", s);
  printf("all: %d %u %ld %zu %s!\n", i, u, l, z, s);
  printf("length of \"%s\" is %zu\n", s, strlen(s));
  printf("100%% done\n");
  return 3;
}
