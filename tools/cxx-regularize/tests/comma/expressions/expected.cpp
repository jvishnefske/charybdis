#include <cstdio>

// Commas the pass leaves: inside expressions, in loop headers, in macros,
// with temporaries, overloaded, dependent. And one that needs parentheses
// to stay an expression.
#define TWICE(x) (x, x)

struct Logger {
  int id;
  explicit Logger(int id) : id(id) {}
  ~Logger() { printf("~Logger %d\n", id); }
  int get() const { return id; }
};

struct Chain {
  int n = 0;
  Chain &operator,(int v) {
    n += v;
    return *this;
  }
};

struct Meters {
  int v;
  explicit Meters(int v) : v(v) {}
};

int pos = 0;
int read() { return pos < 4 ? ++pos : 0; }

template <class T> T last(T a, T b) { return a, b; }

int main() {
  int x;
  int total = 0;
  while (x = read(), x != 0) {
    total += x;
  }
  for (int i = 0, j = 3; i < j; ++i, --j) {
    total += i * j;
  }
  int y = total > 5 ? (total -= 5, total) : 0;
  printf("%d\n", (total++, total));
  int t = TWICE(total);
  Logger(1).get(), printf("after logger\n");
  Chain c;
  c, 1, 2;
  (Meters(total));
  total += 1;
  printf("%d %d %d %d %d\n", total, y, t, c.n, last(3, 4));
  return 0;
}
