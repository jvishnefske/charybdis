// Rewrite target: new/delete. The rewriter must turn the singly linked list
// of `new Node` objects into std::unique_ptr<Node> links (or values in a
// std::vector), the `new int[n]` / `delete[]` buffer into
// std::vector<std::int32_t>(n, 0), and the `new int(42)` into a plain
// local, with every `delete` disappearing.
#include <cstdio>

struct Node {
  int value;
  Node *next;
};

int main() {
  Node *head = nullptr;
  for (int i = 1; i <= 5; i++) {
    Node *n = new Node;
    n->value = i * 10;
    n->next = head;
    head = n;
  }
  int sum = 0;
  for (Node *p = head; p != nullptr; p = p->next) {
    printf("node %d\n", p->value);
    sum += p->value;
  }
  printf("sum %d\n", sum);
  while (head != nullptr) {
    Node *next = head->next;
    delete head;
    head = next;
  }

  int n = 8;
  int *buf = new int[n];
  buf[0] = 1;
  buf[1] = 1;
  for (int i = 2; i < n; i++) {
    buf[i] = buf[i - 1] + buf[i - 2];
  }
  for (int i = 0; i < n; i++) {
    printf("%d ", buf[i]);
  }
  printf("\n");
  delete[] buf;

  int *one = new int(42);
  printf("one %d\n", *one);
  delete one;
  return 0;
}
