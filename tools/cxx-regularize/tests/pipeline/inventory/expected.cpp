#include "charybdis.hpp"

// A small inventory: an array of records, a pointer+length helper, an out
// parameter, and the usual loops.
struct Item {
  std::int32_t id;
  std::uint32_t quantity;
  std::int64_t price_cents;
};

std::int64_t total_value(std::span<const Item> items, std::uint64_t n) {
  std::int64_t total = 0;
  for (const std::uint64_t i : cb::range(0UL, n)) {
    total = cb::add(total, cb::mul(items[i].price_cents, static_cast<std::int64_t>(items[i].quantity)));
  }
  return total;
}

void find_cheapest(std::span<const Item> items, std::uint64_t n, std::int32_t &out_id) {
  std::int64_t best = items[0].price_cents;
  out_id = items[0].id;
  for (const std::uint64_t i : cb::range(1UL, n)) {
    if (items[i].price_cents < best) {
      best = items[i].price_cents;
      out_id = items[i].id;
    }
  }
}

std::int32_t restock(std::span<Item> items, std::uint64_t n, std::uint32_t threshold) {
  std::int32_t changed = 0;
  for (const std::uint64_t i : cb::range(0UL, n)) {
    if (items[i].quantity < threshold) {
      items[i].quantity = cb::wrapping_add(items[i].quantity, 10U);
      changed = cb::add(changed, 1);
    }
  }
  return changed;
}

int main() {
  std::array<Item, 4> stock = {{{1, 3, 1999}, {2, 0, 450}, {3, 12, 12500}, {4, 7, 99}}};
  std::int32_t cheapest = 0;
  find_cheapest(stock, 4, cheapest);
  std::printf("value %ld cheapest %d\n", total_value(stock, 4), cheapest);
  const std::int32_t n = restock(stock, 4, 5);
  {
    const std::int64_t t0 = total_value(stock, 4);
    cb::print("restocked ");
    cb::print(n);
    cb::print(", value now ");
    cb::println(t0);
  }
  return 0;
}
