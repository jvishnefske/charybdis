// In the style of the classic 0/1 knapsack dynamic programme (one row, capacities descending). Own code.
#include "charybdis.hpp"

struct Item {
  std::size_t weight;
  std::int32_t value;
};

std::int32_t knapsack(std::span<const Item> items, std::size_t capacity);

std::int32_t knapsack(std::span<const Item> items, std::size_t capacity) {
  std::vector<std::int32_t> best = std::vector<std::int32_t>(cb::add(capacity, 1UZ), 0);
  for (const Item& it : items) {
    if (it.weight <= capacity) {
      const std::size_t fits = cb::add(cb::sub(capacity, it.weight), 1UZ);
      for (const std::size_t k : cb::range(0UZ, fits)) {
        const std::size_t w = cb::sub(capacity, k);
        const std::int32_t with = cb::add(best[cb::sub(w, it.weight)], it.value);
        if (with > best[w]) {
          best[w] = with;
        }
      }
    }
  }
  return best[capacity];
}

int main() {
  const std::array<Item, 4> small = std::array<Item, 4>{Item{.weight = 1UZ, .value = 1}, Item{.weight = 3UZ, .value = 4}, Item{.weight = 4UZ, .value = 5}, Item{.weight = 5UZ, .value = 7}};
  const std::array<Item, 3> classic = std::array<Item, 3>{Item{.weight = 10UZ, .value = 60}, Item{.weight = 20UZ, .value = 100}, Item{.weight = 30UZ, .value = 120}};
  for (const std::size_t cap : cb::range(0UZ, 10UZ)) {
    cb::print("small, capacity ");
    cb::print(cap);
    cb::print(": ");
    cb::println(knapsack(small, cap));
  }
  const std::int32_t c = knapsack(classic, 50UZ);
  cb::print("classic, capacity 50: ");
  cb::println(c);
  std::vector<Item> many = std::vector<Item>{};
  std::uint32_t seed = 12345U;
  for (const std::size_t i : cb::range(0UZ, 40UZ)) {
    seed = cb::wrapping_add(cb::wrapping_mul(seed, 1103515245U), 12345U);
    const std::size_t w = cb::add(static_cast<std::size_t>(cb::rem(cb::shr(seed, 16U), 23U)), 1UZ);
    const std::int32_t v = cb::add(static_cast<std::int32_t>(cb::rem(cb::shr(seed, 8U), 50U)), static_cast<std::int32_t>(i));
    many.push_back(Item{.weight = w, .value = v});
  }
  const std::int32_t m = knapsack(many, 100UZ);
  cb::print("40 items, capacity 100: ");
  cb::println(m);
  if (c != 220) {
    return 1;
  }
  return 0;
}
