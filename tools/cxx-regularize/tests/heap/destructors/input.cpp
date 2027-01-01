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
  Logger *log = new Logger("work");
  for (int i = 0; i < rounds; ++i) {
    if (i == 1) {
      continue;
    }
    log->log(i);
  }
  delete log;
}

int main() {
  work(3);
  for (int i = 0; i < 2; ++i) {
    Logger *inner = new Logger("loop");
    inner->log(i * 10);
    delete inner;
  }
  // Not the last statement: kept.
  Logger *early = new Logger("early");
  early->log(7);
  delete early;
  std::printf("after\n");
  return 0;
}
