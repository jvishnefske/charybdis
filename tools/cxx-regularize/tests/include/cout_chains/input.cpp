#include <iostream>
#include <string>
#include <vector>

// Stream output of a small inventory: integers of every width, bools,
// enumerations, strings and a chain whose operands print themselves.
enum class Level : int { Low = 1, High = 9 };
enum Kind { Tool, Part };

struct Point {
  int x;
  int y;
};

int traced(int v) {
  std::cout << "[eval " << v << "]";
  return v * 2;
}

std::string label(const Point &p) { return "(" + std::to_string(p.x) + "," + std::to_string(p.y) + ")"; }

int main() {
  std::vector<Point> pts = {{1, 2}, {-3, 4}, {0, 0}};
  for (const Point &p : pts) {
    std::cout << "point " << label(p) << " sum " << p.x + p.y << '\n';
  }
  std::vector<int> none;
  for (int v : none) {
    std::cout << v << std::endl;
  }
  long l = -9000000000L;
  unsigned long ul = 18000000000000000000UL;
  short sh = -32768;
  unsigned u = 4294967295U;
  bool yes = pts.size() == 3;
  std::cout << l << " " << ul << " " << sh << " " << u << std::endl;
  std::cout << yes << " " << (pts.size() > 5) << "\n";
  std::cout << static_cast<int>(Level::High) << " " << Part << '\n';
  std::cout << "a" << traced(1) << "b" << traced(2) << "\n";
  std::string name = "widget";
  std::string_view view = name;
  const char *raw = "raw";
  std::cout << name << ' ' << view << ' ' << raw << ' ' << 'c' << std::endl;
  std::cout << std::endl;
  std::cout << "done\n";
  return 0;
}
