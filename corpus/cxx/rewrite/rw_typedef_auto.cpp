// Rewrite target: typedef, using-aliases and auto. The rewriter must
// replace every alias by the type it names (after mapping int/unsigned
// to fixed-width types), every `auto` by the deduced type, and drop the
// alias declarations; the `const auto&` locals bound to vector elements
// become `const Point` copies (references are not locals in the subset).
#include <cstdio>
#include <vector>

typedef unsigned int u32;
typedef int Score;
using Scores = std::vector<Score>;

struct Point {
  int x;
  int y;
};
typedef struct Point Pt;
using Path = std::vector<Pt>;

Score best(const Scores &s) {
  Score b = s[0];
  for (auto v : s) {
    if (v > b) {
      b = v;
    }
  }
  return b;
}

int main() {
  Scores s = {40, 75, 62, 75, 18};
  auto top = best(s);
  printf("best %d\n", top);
  u32 mask = 0xF0u;
  auto shifted = mask >> 4;
  printf("mask %u shifted %u\n", mask, shifted);
  Path path = {{0, 0}, {3, 4}, {6, 8}, {6, 0}};
  int manhattan = 0;
  for (size_t i = 1; i < path.size(); i++) {
    const auto &a = path[i - 1];
    const auto &b = path[i];
    auto dx = b.x - a.x;
    auto dy = b.y - a.y;
    manhattan += (dx < 0 ? -dx : dx) + (dy < 0 ? -dy : dy);
  }
  printf("manhattan %d\n", manhattan);
  auto count = path.size();
  printf("points %zu\n", count);
  return 0;
}
