#include <cstdio>

// C habits in C++: typedef'd structs and enums, a linked list.
typedef struct Node {
  int value;
  struct Node *next;
} Node;

typedef enum Color { Red, Green, Blue } Color;

typedef struct pair_s {
  int a;
  int b;
} Pair;

static int sum_list(const Node *n) {
  int s = 0;
  for (; n != nullptr; n = n->next) {
    s += n->value;
  }
  return s;
}

static Pair swap_pair(Pair p) { return Pair{p.b, p.a}; }

int main() {
  Node c = {3, nullptr};
  Node b = {2, &c};
  Node a = {1, &b};
  Color col = Green;
  Pair p = swap_pair(Pair{4, 9});
  std::printf("%d %d %d %d\n", sum_list(&a), static_cast<int>(col), p.a, p.b);
  return sum_list(&a) == 6 ? 0 : 1;
}
