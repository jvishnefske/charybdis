#include <cstdio>

// C habits in C++: typedef'd structs and enums, a linked list.
struct Node {
  int value;
  struct Node *next;
};

enum Color { Red, Green, Blue };

struct pair_s {
  int a;
  int b;
};

static int sum_list(const Node *n) {
  int s = 0;
  for (; n != nullptr; n = n->next) {
    s += n->value;
  }
  return s;
}

static pair_s swap_pair(pair_s p) { return pair_s{p.b, p.a}; }

int main() {
  Node c = {3, nullptr};
  Node b = {2, &c};
  Node a = {1, &b};
  Color col = Green;
  pair_s p = swap_pair(pair_s{4, 9});
  std::printf("%d %d %d %d\n", sum_list(&a), static_cast<int>(col), p.a, p.b);
  return sum_list(&a) == 6 ? 0 : 1;
}
