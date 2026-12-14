#include "charybdis.hpp"
#include <cstdio>
#include <map>
#include <string>
#include <vector>

// A small inventory: structs returned by value, pointers into a vector and
// a map walked with const auto&.
struct Item {
  std::string name;
  int count;
  unsigned price;
};

enum class Kind { Tool, Food };

struct Shelf {
  struct Slot {
    int row;
    int col;
  };
  Slot where;
  std::vector<Item> items;
};

Item make_item(const char *name, int count, unsigned price) { return Item{name, count, price}; }

std::uint64_t value_of(const Item &it) { return static_cast<unsigned long>(it.count) * it.price; }

Kind kind_of(const Item &it) { return it.name == "bread" ? Kind::Food : Kind::Tool; }

int main() {
  Shelf shelf = Shelf{{2, 3}, {}};
  shelf.items.push_back(make_item("hammer", 3, 1200));
  shelf.items.push_back(make_item("bread", 10, 250));
  shelf.items.push_back(make_item("saw", 1, 3000));
  Shelf::Slot slot = shelf.where;
  Item *cheapest = &shelf.items[0];
  for (Item &it : shelf.items) {
    if (it.price < cheapest->price) {
      cheapest = &it;
    }
  }
  Item* p = &shelf.items[2];
  std::map<std::string, std::uint64_t> totals = std::map<std::string, unsigned long>{};
  for (const Item &it : shelf.items) {
    totals[it.name] = value_of(it);
  }
  for (const std::pair<const std::string, std::uint64_t> &entry : totals) {
    std::printf("%s=%lu\n", entry.first.c_str(), entry.second);
  }
  Kind k = kind_of(*cheapest);
  std::printf("slot %d,%d cheapest %s food=%d last=%s\n", slot.row, slot.col, cheapest->name.c_str(),
              k == Kind::Food ? 1 : 0, p->name.c_str());
  return 0;
}
