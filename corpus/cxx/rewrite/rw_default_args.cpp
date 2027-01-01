// Rewrite target: default arguments. The rewriter must pass every argument
// explicitly at every call and drop the defaults from the declarations;
// `char fill` becomes std::uint8_t (printed with a one-byte string or its
// code), `const char*` becomes std::string_view.
#include <cstdio>

int scale(int x, int factor = 2, int offset = 0) { return x * factor + offset; }

void banner(const char *text, char fill = '-', int width = 10) {
  for (int i = 0; i < width; i++) {
    putchar(fill);
  }
  printf(" %s\n", text);
}

int main() {
  printf("%d\n", scale(5));
  printf("%d\n", scale(5, 3));
  printf("%d\n", scale(5, 3, -1));
  banner("start");
  banner("middle", '=');
  banner("end", '*', 4);
  return 0;
}
