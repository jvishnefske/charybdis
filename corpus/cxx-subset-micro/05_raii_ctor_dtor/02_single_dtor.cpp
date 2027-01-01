#include <cstdint>
#include <cstdio>

struct Guard {
  std::int32_t id;
  ~Guard() { std::printf("drop=%d\n", this->id); }
};

int main() {
  {
    Guard g{7};
    std::printf("body=%d\n", g.id);
  }
  std::printf("checksum=7\n");
  return 0;
}
