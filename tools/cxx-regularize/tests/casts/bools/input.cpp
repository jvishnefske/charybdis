#include <cstdio>

// Conversions to bool written as comparisons.
struct Node {
  int value;
  Node *next;
};

int count(const Node *n) {
  int c = 0;
  while (n) {
    c = c + 1;
    n = n->next;
  }
  return c;
}

int main() {
  Node c3 = {3, nullptr};
  Node c2 = {2, &c3};
  Node c1 = {1, &c2};
  int flags = 6;
  bool has_two = flags & 2;
  bool none = !flags;
  int k = 0;
  while (1) {
    k = k + 1;
    if (k >= 3) {
      break;
    }
  }
  if (flags && k) {
    std::printf("both\n");
  }
  std::printf("%d %d %d %d %d\n", count(&c1), has_two, none, k ? 10 : 20, c1.next ? 1 : 0);
  return 0;
}
