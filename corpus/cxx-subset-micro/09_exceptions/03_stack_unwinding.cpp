#include <cstdint>
#include <cstdio>

static std::int32_t acc = 0;
struct Mark {
  std::int32_t v;
  ~Mark() { acc += v; }
};

void inner() {
  Mark m{15};
  throw 1;
}

int main() {
  try {
    Mark outer{5};
    inner();
  } catch (int) {
  }
  std::printf("checksum=%d\n", acc);
  return 0;
}
