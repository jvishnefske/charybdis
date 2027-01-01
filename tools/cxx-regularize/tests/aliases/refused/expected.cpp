#include "charybdis.hpp"
#include <cstdio>
#include <vector>

// Aliases kept, each for its own reason.
typedef int Triple[3];
typedef int (*BinOp)(int, int);
typedef int Fn(int);
template <class T> using Vec = std::vector<T>;
typedef long long Big;
typedef int Num, *NumPtr;
using Ref = int &;
using Size = unsigned;
#define MAKE(n) Size n = 0

struct Stack {
  using value_type = int;
  std::vector<value_type> items;
};

static int add(int a, int b) { return a + b; }
static int twice(int x) { return 2 * x; }

int main() {
  Triple t = {1, 2, 3};
  BinOp op = add;
  Fn *f = twice;
  Vec<int> v = {4, 5};
  Big b = 1LL << 40;
  std::int32_t n = 7;
  std::int32_t* np = &n;
  int z = 9;
  Ref r = z;
  MAKE(k);
  std::uint32_t m = 3;
  Stack s;
  s.items.push_back(m);
  Stack::value_type top = s.items.back();
  std::printf("%d %d %d %d %lld %d %d %u %u %d\n", t[2], op(1, 2), f(4), v[1], b, *np, r, k, m, top);
  return 0;
}
