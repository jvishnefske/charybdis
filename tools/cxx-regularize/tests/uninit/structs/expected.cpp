#include <cstdio>
#include <string>
#include <vector>

// Class types: trivial default constructors leave members indeterminate,
// the others initialize them already.
struct Point {
  int x;
  int y;
};

class Account {
  long balance;

public:
  void open(long b) { balance = b; }
  long get() const { return balance; }
};

struct Named {
  std::string name;
  int id;
};

struct Counter {
  int n = 0;
};

enum class Mode { Fast, Slow };

static Point mid(Point a, Point b) {
  Point m{};
  m.x = (a.x + b.x) / 2;
  m.y = (a.y + b.y) / 2;
  return m;
}

int main() {
  Point p{};
  p.x = 4;
  p.y = 8;
  Point q = mid(p, Point{0, 0});
  Account acct{};
  acct.open(250);
  Named who;
  who.name = "ada";
  who.id = 7;
  Counter c;
  ++c.n;
  std::string label;
  std::vector<int> xs;
  xs.push_back(q.x);
  Mode mode{};
  mode = Mode::Slow;
  label = who.name;
  std::printf("%d %d %ld %s %d %d %zu %d\n", q.x, q.y, acct.get(), label.c_str(), who.id, c.n, xs.size(),
              mode == Mode::Slow ? 1 : 0);
  return 0;
}
