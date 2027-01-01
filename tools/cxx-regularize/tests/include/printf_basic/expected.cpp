#include "charybdis.hpp"

// A small table report in the printf style ordinary code uses.
struct Item {
  const char *name;
  int qty;
  unsigned price;
};

static const Item items[] = {{"bolt", 120, 3}, {"nut", -2, 1}, {"washer", 0, 4000000000U}};

int main() {
  const std::size_t n = sizeof(items) / sizeof(items[0]);
  cb::print(n);
  cb::println(" items");
  for (std::size_t i = 0; i < n; ++i) {
    printf("%-8s", items[i].name); // a flag: kept
    cb::print(" qty=");
    cb::print(items[i].qty);
    cb::print(" price=");
    cb::println(items[i].price);
  }
  for (int i = 0; i < 0; ++i) {
    cb::print("never ");
    cb::println(i);
  }
  int lo = std::numeric_limits<int>::min();
  int hi = std::numeric_limits<int>::max();
  cb::print(lo);
  cb::print(" ");
  cb::println(hi);
  cb::print(-1);
  cb::print("|");
  cb::print(4294967295U);
  cb::print("|");
  cb::print(-1L);
  cb::print("|");
  cb::println(18446744073709551615UL);
  cb::print(50);
  cb::println("%");
  short s = -7;
  unsigned short us = 65535;
  signed char sc = -128;
  cb::print(static_cast<std::int32_t>(s));
  cb::print(" ");
  cb::print(static_cast<std::int32_t>(us));
  cb::print(" ");
  cb::println(static_cast<std::int32_t>(sc));
  cb::println(static_cast<std::uint32_t>(lo));
  cb::println("tab\there \"quoted\" back\\slash");
  cb::print("no newline");
  cb::print("\n");
  cb::println("two\nlines");
  cb::print("cut");
  cb::print("lit and ");
  cb::println(items[0].name);
  return 0;
}
