#include <cstdint>
#include <cstdio>

template <typename T>
struct Pair {
  T a;
  T b;
};

int main() {
  Pair<std::int32_t> p{7, 8};
  Pair<std::int64_t> q{100, 200};
  std::printf("checksum=%lld\n", static_cast<long long>(p.a + p.b) + q.a + q.b);
  return 0;
}
