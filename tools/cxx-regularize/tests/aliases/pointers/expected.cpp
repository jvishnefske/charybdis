#include <cstdio>

// Aliases of pointers: replaced where the text is the type, kept where a
// qualifier or a second declarator would change what the text means.
struct Cell {
  int v;
};

typedef Cell *CellPtr;
typedef int *IntPtr;

static int read(Cell* c) { return c->v; }

static void show(const char* label, int v) { std::printf("%s=%d\n", label, v); }

int main() {
  Cell cells[3] = {{4}, {5}, {6}};
  Cell* first = &cells[0];
  const CellPtr fixed = &cells[1];
  int x = 1;
  int y = 2;
  IntPtr px = &x, py = &y;
  const char* names[] = {"a", "b", "c"};
  for (int i = 0; i < 3; ++i) {
    show(names[i], read(&cells[i]));
  }
  fixed->v += *px + *py;
  std::printf("%d %d\n", first->v, fixed->v);
  return 0;
}
