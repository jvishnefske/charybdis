#include <cstdio>

// Pointers step like integers.
int sum(const int *begin, const int *end) {
  int total = 0;
  while (begin != end) {
    total = total + *begin;
    begin = begin + 1;
  }
  return total;
}

void fill(int *out, int count, int value) {
  while (count > 0) {
    *out = value;
    out = out + 1;
    value = value * 2;
    count = count - 1;
  }
}

int main() {
  int data[5];
  fill(data, 5, 1);
  const int *p = data;
  p = p + 1;
  p = p + 2;
  p = p - 1;
  std::printf("%d %d\n", sum(data, data + 5), *p);
  const char *text = "hello";
  int len = 0;
  while (*text != '\0') {
    text = text + 1;
    len = len + 1;
  }
  std::printf("len=%d\n", len);
  return 0;
}
