#include <stdio.h>

// A text box drawn with puts and putchar, and output in every statement
// position: if / else branches, loop bodies, switch cases.
void row(int width, char edge) {
  if (edge == '+')
    putchar('+');
  else
    putchar('|');
  for (int i = 0; i < width; ++i)
    putchar(edge == '+' ? '-' : ' ');
  putchar(edge);
  putchar('\n');
}

void describe(int code) {
  switch (code) {
  case 0:
    puts("zero");
    break;
  case 1:
    printf("one=%d\n", code);
    break;
  default:
    printf("other: %d (%s)\n", code, code < 0 ? "negative" : "positive");
    break;
  }
}

int main() {
  const char *title = "box";
  row(5, '+');
  row(5, '|');
  row(5, '+');
  puts(title);
  puts("");
  int n = 3;
  while (n > 0)
    printf("n=%d\n", n--);
  for (int i = -2; i <= 2; ++i)
    describe(i);
  if (n == 0)
    printf("%d left\n", n);
  else if (n < 0)
    puts("negative");
  putchar('!');
  putchar('\n');
  return 0;
}
