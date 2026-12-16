#include "slice_rt.hpp"

struct Ring {
  std::array<std::int32_t, 8> buf;
  std::size_t head;
  std::size_t len;
};

void ring_push(Ring& r, std::int32_t val) {
  const std::size_t pos = (r.head + r.len) % 8;
  r.buf[pos] = val;
  if (r.len < 8) {
    r.len = r.len + 1;
  } else {
    r.head = (r.head + 1) % 8;
  }
}

std::int32_t ring_sum(const Ring& r) {
  std::int32_t acc = 0;
  for (std::size_t i = 0; i < r.len; ++i) {
    const std::size_t idx = (r.head + i) % 8;
    acc = acc + r.buf[idx];
  }
  return acc;
}

int main() {
  Ring r = Ring{
    .buf = std::array<std::int32_t, 8>{0, 0, 0, 0, 0, 0, 0, 0},
    .head = 0,
    .len = 0
  };
  for (std::size_t i = 0; i < 12; ++i) {
    ring_push(r, static_cast<std::int32_t>((i + 1) * 5));
  }
  slice_rt::println(ring_sum(r));
  return 0;
}
