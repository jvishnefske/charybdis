#include <cstdio>
#include <string>

// Where const would change which function is called, nothing changes.
struct Buffer {
  int data[4];
  int &at(int i) { return data[i]; }
  const int &at(int i) const { return data[i]; }
  int size() const { return 4; }
};

static void describe(int &x) { std::printf("non-const %d\n", x); }
static void describe(const int &x) { std::printf("const %d\n", x); }

static int peek(int &x) { return x; }
static long peek(long &x) { return x; }

int main() {
  Buffer b{{1, 2, 3, 4}};
  const int first = b.at(0);
  const int n = b.size();
  int k = 5;
  describe(k);
  long w = 7;
  int z = 8;
  std::printf("%d %d %d %ld\n", first, n, peek(z), peek(w));
  return 0;
}
