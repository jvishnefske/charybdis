#include "charybdis.hpp"
#include <cstdio>

// Conversions to bool written as comparisons.
struct Node {
  int value;
  Node *next;
};

int count(const Node *n) {
  int c = 0;
  while (n != nullptr) {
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
  bool has_two = (flags & 2) != 0;
  bool none = !(flags != 0);
  int k = 0;
  while (true) {
    k = k + 1;
    if (k >= 3) {
      break;
    }
  }
  if (flags != 0 && k != 0) {
    std::printf("both\n");
  }
  std::printf("%d %d %d %d %d\n", count(&c1), static_cast<std::int32_t>(has_two), static_cast<std::int32_t>(none), k != 0 ? 10 : 20, c1.next != nullptr ? 1 : 0);
  return 0;
}
