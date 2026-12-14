// Calls inside templates. A call that does not depend on the template
// arguments is the same call in every instantiation and is written in the
// template; a dependent call keeps the defaults it relies on, and only the
// defaults before them leave the declaration.
#include <cstdio>

static void cell(long v, int width, char fill = '.') {
  for (int i = 0; i < width - 1; ++i) {
    std::printf("%c", fill);
  }
  std::printf("%ld|", v);
}

static int banner(int n) { return n * 11; }

template <typename T> void row(T a, T b) {
  // Not dependent: written here, once for every instantiation.
  std::printf("%d ", banner(3));
  // Dependent: relies on the default of `fill` only.
  cell(a, 2);
  cell(b, 4);
  std::printf("\n");
}

int main() {
  cell(1, 6, '.');
  cell(2, 3, '.');
  cell(3, 4, '*');
  std::printf("\n");
  row(10, 20);
  row(30L, 40L);
  return banner(0);
}
