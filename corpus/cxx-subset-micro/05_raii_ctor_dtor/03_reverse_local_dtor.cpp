#include <cstdint>
#include <cstdio>

struct Guard {
  std::int32_t id;
  ~Guard() { std::printf("drop=%d\n", this->id); }
};

int main() {
  {
    Guard a{1};
    Guard b{2};
    std::printf("in=%d,%d\n", a.id, b.id);
  }
  std::printf("checksum=12\n");
  return 0;
}
