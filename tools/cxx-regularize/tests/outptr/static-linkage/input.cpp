// Not a whole program: only functions with internal linkage change, and
// every declaration of them does.
static void store(int *out, int v);

namespace {
void twice(int *x) { *x = *x * 2; }
} // namespace

void exported(int *out) { *out = 1; }

static void store(int *out, int v) { *out = v; }

int use() {
  int a = 0;
  store(&a, 21);
  twice(&a);
  int b = 0;
  exported(&b);
  return a + b;
}
