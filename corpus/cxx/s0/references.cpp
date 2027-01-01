#include "charybdis.hpp"

// References as parameters: out parameters through T&, in-out counters,
// read-only const T&, and references to elements and fields passed on.

struct Stats {
  std::int32_t min;
  std::int32_t max;
  std::int64_t sum;
};

void divmod(std::int32_t a, std::int32_t b, std::int32_t& q, std::int32_t& r);

void bump(std::uint32_t& counter);

void swap_values(std::int32_t& a, std::int32_t& b);

void observe(Stats& s, std::int32_t x);

void report(const Stats& s);

void divmod(std::int32_t a, std::int32_t b, std::int32_t& q, std::int32_t& r) {
  q = cb::div(a, b);
  r = cb::rem(a, b);
}

void bump(std::uint32_t& counter) {
  counter = cb::add(counter, 1U);
}

void swap_values(std::int32_t& a, std::int32_t& b) {
  const std::int32_t t = a;
  a = b;
  b = t;
}

void observe(Stats& s, std::int32_t x) {
  if (x < s.min) {
    s.min = x;
  }
  if (x > s.max) {
    s.max = x;
  }
  s.sum = cb::add(s.sum, static_cast<std::int64_t>(x));
}

void report(const Stats& s) {
  cb::print("min=");
  cb::print(s.min);
  cb::print(" max=");
  cb::print(s.max);
  cb::print(" sum=");
  cb::println(s.sum);
}

int main() {
  std::int32_t q = 0;
  std::int32_t r = 0;
  divmod(17, 5, q, r);
  cb::print(q);
  cb::print(" ");
  cb::println(r);
  divmod(-17, 5, q, r);
  cb::print(q);
  cb::print(" ");
  cb::println(r);
  std::uint32_t calls = 0U;
  for (const std::int32_t i : cb::range(0, 4)) {
    bump(calls);
    cb::print(i);
  }
  cb::println("");
  cb::println(calls);
  std::int32_t x = 1;
  std::int32_t y = 2;
  swap_values(x, y);
  cb::print(x);
  cb::println(y);
  std::array<std::int32_t, 3> arr = std::array<std::int32_t, 3>{7, 8, 9};
  std::int32_t outside = 0;
  swap_values(arr[2], outside);
  cb::print(arr[2]);
  cb::print(" ");
  cb::println(outside);
  Stats s = Stats{.min = std::numeric_limits<std::int32_t>::max(), .max = std::numeric_limits<std::int32_t>::min(), .sum = 0L};
  const std::array<std::int32_t, 6> data = std::array<std::int32_t, 6>{4, -9, 15, 0, 2, 2147483647};
  for (const std::int32_t d : data) {
    observe(s, d);
  }
  report(s);
  bump(calls);
  cb::println(calls);
  std::array<Stats, 2> both = std::array<Stats, 2>{s, s};
  observe(both[1], -100);
  report(both[0]);
  report(both[1]);
  return 0;
}
