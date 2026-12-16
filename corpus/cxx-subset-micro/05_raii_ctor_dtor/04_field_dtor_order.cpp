#include <cstdint>
#include <cstdio>

struct Guard {
  std::int32_t id;
  ~Guard() { std::printf("drop=%d\n", this->id); }
};

struct Pair {
  Guard first;
  Guard second;
};

int main() {
  {
    Pair p{Guard{1}, Guard{2}};
    std::printf("in=%d,%d\n", p.first.id, p.second.id);
  }
  std::printf("checksum=21\n");
  return 0;
}
