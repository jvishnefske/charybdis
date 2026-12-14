#include <cstdio>
#include <string>

// `return a, b;`: a is evaluated, b is returned.
int steps = 0;

void step(const char *what) {
  ++steps;
  printf("step %s\n", what);
}

int clamp(int v, int lo, int hi) {
  if (v < lo) {
    step("low");
    return lo;
  }
  if (v > hi) {
    step("high");
    return hi;
  }
  step("in");
  step("range");
  return v;
}

long widen(int v) { steps += 1; return v; }

void finish() { step("finish"); return void(); }

int &slot(int *arr, int i) { step("slot"); return arr[i]; }

// A class result: the comma's operand is copied, an id-expression would be
// moved. Kept.
std::string name(int v) {
  std::string s = "n" + std::to_string(v);
  return step("name"), s;
}

int main() {
  printf("%d\n", clamp(-5, 0, 10));
  printf("%d\n", clamp(50, 0, 10));
  printf("%d\n", clamp(7, 0, 10));
  printf("%ld\n", widen(-3));
  finish();
  int arr[2] = {1, 2};
  slot(arr, 1) = 9;
  printf("%d %d %s %d\n", arr[0], arr[1], name(4).c_str(), steps);
  return 0;
}
