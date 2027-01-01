#include "charybdis.hpp"

// Stream output of a small inventory: integers of every width, bools,
// enumerations, strings and a chain whose operands print themselves.
enum class Level : int { Low = 1, High = 9 };
enum Kind { Tool, Part };

struct Point {
  int x;
  int y;
};

int traced(int v) {
  cb::print("[eval ");
  cb::print(v);
  cb::print("]");
  return v * 2;
}

std::string label(const Point &p) { return "(" + std::to_string(p.x) + "," + std::to_string(p.y) + ")"; }

int main() {
  std::vector<Point> pts = {{1, 2}, {-3, 4}, {0, 0}};
  for (const Point &p : pts) {
    cb::print("point ");
    cb::print(label(p));
    cb::print(" sum ");
    cb::println(p.x + p.y);
  }
  std::vector<int> none;
  for (int v : none) {
    cb::println(v);
  }
  long l = -9000000000L;
  unsigned long ul = 18000000000000000000UL;
  short sh = -32768;
  unsigned u = 4294967295U;
  bool yes = pts.size() == 3;
  cb::print(l);
  cb::print(" ");
  cb::print(ul);
  cb::print(" ");
  cb::print(sh);
  cb::print(" ");
  cb::println(u);
  cb::print(static_cast<std::int32_t>(yes));
  cb::print(" ");
  cb::println(static_cast<std::int32_t>(pts.size() > 5));
  cb::print(static_cast<int>(Level::High));
  cb::print(" ");
  cb::println(static_cast<std::int32_t>(Part));
  cb::print("a");
  cb::print(traced(1));
  cb::print("b");
  cb::println(traced(2));
  std::string name = "widget";
  std::string_view view = name;
  const char *raw = "raw";
  cb::print(name);
  cb::print(" ");
  cb::print(view);
  cb::print(" ");
  cb::print(raw);
  cb::println(" c");
  cb::print("\n");
  cb::println("done");
  return 0;
}
