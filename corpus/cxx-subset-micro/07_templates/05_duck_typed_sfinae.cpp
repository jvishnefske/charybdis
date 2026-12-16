#include <cstdint>
#include <cstdio>
#include <type_traits>

struct Alpha { std::int32_t val() const { return 11; } };
struct Beta { std::int32_t val() const { return 22; } };

template <typename T>
std::int32_t call_val(const T& x) {
  return x.val();
}

int main() {
  Alpha a{};
  Beta b{};
  std::printf("checksum=%d\n", call_val(a) + call_val(b));
  return 0;
}
