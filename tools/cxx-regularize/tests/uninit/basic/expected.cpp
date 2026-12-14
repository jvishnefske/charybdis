#include <cstddef>
#include <cstdio>

// Locals declared first and assigned on every path before they are read.
struct Node {
  int value;
  Node *next;
};

static int classify(int x) {
  int kind = 0;
  if (x < 0) {
    kind = -1;
  } else if (x == 0) {
    kind = 0;
  } else {
    kind = 1;
  }
  return kind;
}

static const Node *find(const Node *head, int v) {
  const Node *hit = nullptr;
  bool found = false;
  found = false;
  hit = nullptr;
  for (const Node *n = head; n != nullptr; n = n->next) {
    if (n->value == v) {
      hit = n;
      found = true;
      break;
    }
  }
  return found ? hit : nullptr;
}

int main() {
  Node c{30, nullptr};
  Node b{20, &c};
  Node a{10, &b};
  long sum = 0;
  unsigned long count = 0, i = 0;
  std::size_t width = 0;
  double mean{};
  sum = 0;
  count = 0;
  for (i = 0; i < 5; ++i) {
    sum += classify(static_cast<int>(i) - 2);
    ++count;
  }
  width = sizeof(Node);
  mean = static_cast<double>(sum) / static_cast<double>(count);
  const Node *f = find(&a, 20);
  std::printf("%ld %lu %.2f %d %d\n", sum, count, mean, f != nullptr ? f->value : -1, width > 0 ? 1 : 0);
  return 0;
}
