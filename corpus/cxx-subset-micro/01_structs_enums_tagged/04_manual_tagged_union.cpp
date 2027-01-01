#include <cstdint>
#include <cstdio>

struct Tagged {
  std::int32_t tag;
  union {
    std::int32_t i;
    std::int64_t l;
  };
};

std::int64_t read_val(const Tagged& t) {
  if (t.tag == 0) return static_cast<std::int64_t>(t.i);
  return t.l;
}

int main() {
  Tagged a{};
  a.tag = 0;
  a.i = 42;
  Tagged b{};
  b.tag = 1;
  b.l = 1000;
  std::printf("checksum=%lld\n", static_cast<long long>(read_val(a) + read_val(b)));
  return 0;
}
