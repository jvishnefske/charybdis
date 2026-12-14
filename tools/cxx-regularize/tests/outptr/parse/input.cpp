#include <cstdio>

// A tiny number parser: the position is advanced through a pointer to a
// pointer, the result comes back through an out parameter.
bool parseNumber(const char **cursor, int *value) {
  const char *p = *cursor;
  if (*p < '0' || *p > '9') {
    return false;
  }
  int v = 0;
  while (*p >= '0' && *p <= '9') {
    v = v * 10 + (*p - '0');
    ++p;
  }
  *value = v;
  *cursor = p;
  return true;
}

void skipSpaces(const char **cursor) {
  while (**cursor == ' ') {
    ++*cursor;
  }
}

int main() {
  const char *text = "12 345 6x";
  const char *cur = text;
  int sum = 0;
  int count = 0;
  while (true) {
    skipSpaces(&cur);
    int v = 0;
    if (!parseNumber(&cur, &v)) {
      break;
    }
    sum += v;
    ++count;
  }
  std::printf("%d numbers, sum %d, stopped at '%c'\n", count, sum, *cur);
  return 0;
}
