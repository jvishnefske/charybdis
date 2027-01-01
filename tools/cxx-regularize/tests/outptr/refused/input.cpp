#include <cstdio>

// What the pass leaves alone.

// Null-checked: the pointer may legitimately be null.
void maybeSet(int *out, int v) {
  if (out != nullptr) {
    *out = v;
  }
}

// Called with a pointer variable: f(*p) could be undefined where f(p) was not.
void setOne(int *out) { *out = 1; }

// Offset: not a single object.
int second(const int *p) { return *p + *(p + 1); }

// Its address is taken.
void setTwo(int *out) { *out = 2; }

// Passed on to another function.
void forward(int *out) {
  *out = 0;
  setOne(out);
}

// A default argument.
int fallback = 0;
void setThree(int *out = &fallback) { *out = 3; }

#define SET(p) (*(p) = 4)
// Dereferenced inside a macro.
void setFour(int *out) { SET(out); }

int main() {
  int a = 0;
  maybeSet(&a, 5);
  maybeSet(nullptr, 6);
  int *pa = &a;
  setOne(pa);
  int arr[2] = {7, 8};
  int s = second(arr);
  void (*fp)(int *) = setTwo;
  fp(&a);
  int b = 0;
  forward(&b);
  setThree();
  int c = 0;
  setFour(&c);
  std::printf("%d %d %d %d %d\n", a, s, b, fallback, c);
  return 0;
}
