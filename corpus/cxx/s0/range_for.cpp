#include "charybdis.hpp"

// Range-for in its three forms (by const reference, by mutable reference,
// by copy) over std::array, std::vector and std::span parameters.

struct Item {
  std::int32_t id;
  std::uint32_t weight;
};

std::uint32_t total_weight(std::span<const Item> items);

void scale(std::span<std::int64_t> xs, std::int64_t k);

std::int64_t sum(std::span<const std::int64_t> xs);

std::uint32_t total_weight(std::span<const Item> items) {
  std::uint32_t t = 0U;
  for (const Item& it : items) {
    t = cb::add(t, it.weight);
  }
  return t;
}

void scale(std::span<std::int64_t> xs, std::int64_t k) {
  for (std::int64_t& x : xs) {
    x = cb::mul(x, k);
  }
}

std::int64_t sum(std::span<const std::int64_t> xs) {
  std::int64_t s = 0L;
  for (const std::int64_t x : xs) {
    s = cb::add(s, x);
  }
  return s;
}

int main() {
  std::array<std::int32_t, 5> a = std::array<std::int32_t, 5>{3, 1, 4, 1, 5};
  for (const std::int32_t x : a) {
    cb::print(x);
    cb::print(" ");
  }
  cb::println("");
  for (std::int32_t& x : a) {
    x = cb::mul(x, x);
  }
  for (const std::int32_t& x : a) {
    cb::print(x);
    cb::print(" ");
  }
  cb::println("");
  std::vector<std::int64_t> v = std::vector<std::int64_t>{10L, -20L, 30L};
  cb::println(sum(v));
  scale(v, -3L);
  for (const std::int64_t x : v) {
    cb::print(x);
    cb::print(" ");
  }
  cb::println("");
  cb::println(sum(v));
  std::array<std::int64_t, 3> b = std::array<std::int64_t, 3>{1L, 2L, 3L};
  scale(b, 7L);
  cb::println(sum(b));
  const std::vector<Item> items = std::vector<Item>{Item{.id = 1, .weight = 5U}, Item{.id = 2, .weight = 7U}, Item{.id = 3, .weight = 11U}};
  cb::println(total_weight(items));
  for (const Item& it : items) {
    cb::print(it.id);
    cb::print(":");
    cb::print(it.weight);
    cb::print(" ");
  }
  cb::println("");
  std::array<Item, 2> pair = std::array<Item, 2>{Item{.id = 8, .weight = 1U}, Item{.id = 9, .weight = 2U}};
  for (Item& it : pair) {
    it.weight = cb::mul(it.weight, 100U);
  }
  cb::println(total_weight(pair));
  std::vector<std::uint8_t> bytes = std::vector<std::uint8_t>{};
  for (const std::int32_t x : a) {
    bytes.push_back(static_cast<std::uint8_t>(x));
  }
  std::uint32_t bsum = 0U;
  for (const std::uint8_t x : bytes) {
    bsum = cb::add(bsum, static_cast<std::uint32_t>(x));
  }
  cb::println(bsum);
  return 0;
}
