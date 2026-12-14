#include "charybdis.hpp"
#include <cstdio>
#include <string>

struct Node {
  int value;
  Node *next;
};

struct Loud {
  int id;
  explicit Loud(int i) : id(i) {}
  ~Loud() { std::printf("~Loud %d\n", id); }
};

int consume(const int *p) { return *p; }

int next(int &seed) { return ++seed; }

// What the pass leaves alone.
int main() {
  // Brace-initialised with elements (aggregate and parenthesised
  // initialisation differ).
  Node *a = new Node{1, nullptr};
  // Linked into a structure: the raw pointer is stored.
  Node *c = new Node();
  c->value = 0;
  a->next = c;
  std::unique_ptr<Node> b = std::make_unique<Node>();
  b->value = 2;
  b->next = a;
  int s = b->value + b->next->value;
  delete a;
  delete c;
  // Passed to a function as a raw pointer.
  int *q = new int(5);
  s += consume(q);
  delete q;
  // An argument with a side effect.
  int seed = 0;
  int *r = new int(next(seed));
  s += *r;
  delete r;
  // Never deleted.
  int *leak = new int(1);
  s += *leak;
  // Deleted conditionally.
  int *maybe = new int(2);
  if (s > 0) {
    delete maybe;
  }
  // A destructor, with a later local destroyed in between.
  {
    Loud *l = new Loud(1);
    Loud other(2);
    s += l->id + other.id;
    delete l;
  }
  // An array of objects with destructors.
  std::string *names = new std::string[2];
  names[0] = "x";
  delete[] names;
  std::printf("%d\n", s);
  return 0;
}
