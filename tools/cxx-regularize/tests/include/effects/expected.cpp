#include "charybdis.hpp"

// printf evaluates every argument before it prints. The split form keeps
// that only when at most one argument has an effect and the others cannot
// see it.
int counter = 0;

int tick() {
  cb::print("<tick>");
  return ++counter;
}

int square(int x) { return x * x; }

int main() {
  int base = 10;
  std::vector<int> v = {4, 5, 6};
  // The effect is printed first: nothing to hoist.
  cb::print(tick());
  cb::println(" is first");
  // One effect after a literal: hoisted, the other operands are locals.
  {
    const std::int32_t t0 = tick();
    cb::print("base=");
    cb::print(base);
    cb::print(" tick=");
    cb::print(t0);
    cb::print(" size=");
    cb::println(v.size());
  }
  // An effect in the last position, a local that does not escape.
  for (int i = 0; i < 3; ++i) {
    {
      const std::int32_t t1 = square(i);
      cb::print("i=");
      cb::print(i);
      cb::print(" sq=");
      cb::println(t1);
    }
  }
  // A global read next to the call that changes it: kept.
  printf("counter=%d tick=%d\n", counter, tick());
  // Two effects: kept (the order of evaluation is unspecified).
  printf("%d %d\n", square(2), square(3));
  // An argument whose address escapes: kept.
  int seen = 1;
  int *where = &seen;
  printf("seen=%d sq=%d\n", seen, square(*where));
  return counter;
}
