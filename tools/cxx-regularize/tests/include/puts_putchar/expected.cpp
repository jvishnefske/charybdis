#include "charybdis.hpp"

// A text box drawn with puts and putchar, and output in every statement
// position: if / else branches, loop bodies, switch cases.
void row(int width, char edge) {
  if (edge == '+')
    cb::print("+");
  else
    cb::print("|");
  for (int i = 0; i < width; ++i)
    putchar(edge == '+' ? '-' : ' ');
  putchar(edge);
  cb::print("\n");
}

void describe(int code) {
  switch (code) {
  case 0:
    cb::println("zero");
    break;
  case 1:
    cb::print("one=");
    cb::println(code);
    break;
  default:
    cb::print("other: ");
    cb::print(code);
    cb::print(" (");
    cb::print(code < 0 ? "negative" : "positive");
    cb::println(")");
    break;
  }
}

int main() {
  const char *title = "box";
  row(5, '+');
  row(5, '|');
  row(5, '+');
  cb::println(title);
  cb::print("\n");
  int n = 3;
  while (n > 0) {
    const std::int32_t t0 = n--;
    cb::print("n=");
    cb::println(t0);
  }
  for (int i = -2; i <= 2; ++i)
    describe(i);
  if (n == 0) {
    cb::print(n);
    cb::println(" left");
  } else if (n < 0)
    cb::println("negative");
  cb::print("!");
  cb::print("\n");
  return 0;
}
