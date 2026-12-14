#include <cstdio>
#include <map>
#include <utility>
#include <vector>

// Everything here keeps its auto, each for its own reason.
#define DECL_AUTO(name, value) auto name = value

struct Hidden {
  int get() const { return secret().v; }

private:
  struct Secret {
    int v;
  };
  Secret secret() const { return Secret{42}; }

public:
  Hidden::Secret peek() const { return secret(); }
};

auto make_local() {
  struct Local {
    int v;
  };
  return Local{5};
}

struct Total {
  long sum;
};

int twice(int x) { return 2 * x; }

int main() {
  std::vector<int> v = {3, 1, 2};
  std::map<int, int> m = {{1, 10}, {2, 20}};
  auto [k, val] = *m.begin();
  decltype(auto) first = v[0];
  auto il = {1, 2, 3};
  auto &&ref = v[1];
  int x = 5;
  const auto cp = &x;
  auto p = &x, q = &v[0];
  auto it = v.begin();
  auto big = 1LL << 40;
  auto fp = &twice;
  DECL_AUTO(y, 7);
  auto loc = make_local();
  auto h = Hidden{}.peek();
  int Total = 3;
  auto t = ::Total{9};
  std::printf("%d %d %d %zu %d %d %d %d %d %lld %d %d %d %d %ld %d\n", k, val, first, il.size(), ref, *cp, *p,
              *q, *it, big, fp(1), y, loc.v, h.v, t.sum, Total);
  return 0;
}
