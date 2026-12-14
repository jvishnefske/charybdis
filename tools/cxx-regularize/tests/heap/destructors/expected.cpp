#include "charybdis.hpp"
#include <cstdio>
#include <string>

// Objects with destructors: rewritten only where the delete is the last
// statement of the block, so the destructor runs at the same point.
struct Logger {
  std::string name;
  explicit Logger(const char *n) : name(n) { std::printf("open %s\n", name.c_str()); }
  ~Logger() { std::printf("close %s\n", name.c_str()); }
  void log(int v) const { std::printf("%s: %d\n", name.c_str(), v); }
};

void work(int rounds) {
  std::unique_ptr<Logger> log = std::make_unique<Logger>("work");
  for (int i = 0; i < rounds; ++i) {
    if (i == 1) {
      continue;
    }
    log->log(i);
  }
}

int main() {
  work(3);
  for (int i = 0; i < 2; ++i) {
    std::unique_ptr<Logger> inner = std::make_unique<Logger>("loop");
    inner->log(i * 10);
  }
  // Not the last statement: kept.
  Logger *early = new Logger("early");
  early->log(7);
  delete early;
  std::printf("after\n");
  return 0;
}
