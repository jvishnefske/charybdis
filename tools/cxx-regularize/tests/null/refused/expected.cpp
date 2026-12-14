#include <cstdio>

int counter = 0;

// What the pass leaves alone.

// Not a constant scalar: written through.
void store(int *out, int v) {
  if (out != nullptr) {
    *out = v;
  }
}

// A call before the last read: the callee could change the pointee.
int afterLog(const int *p) {
  std::printf("checking\n");
  return p ? *p : 0;
}

// A write to a global before the read (the pointee may be that global).
int bump(const int *p) {
  counter = counter + 1;
  return p == nullptr ? 0 : *p;
}

// A call in a loop that also reads the pointee.
int loop(const int *p) {
  int s = 0;
  for (int i = 0; i < 2; ++i) {
    if (p) {
      s += *p;
    }
    std::printf("round %d\n", i);
  }
  return s;
}

// Called with an uninitialised variable: copying it would read it.
int maybe(const int *p, bool use) { return use && p != nullptr ? *p : -1; }

// Called with another argument that has a side effect.
int pair(const int *p, int q) { return p == nullptr ? q : *p + q; }

int main() {
  int x = 5;
  store(&x, 6);
  std::printf("%d %d %d\n", afterLog(&x), bump(&counter), loop(&x));
  int unset;
  std::printf("%d\n", maybe(&unset, false));
  std::printf("%d\n", pair(&x, x = 9));
  return 0;
}
