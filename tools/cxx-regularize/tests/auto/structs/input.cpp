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

auto make_item(const char *name, int count, unsigned price) { return Item{name, count, price}; }

auto value_of(const Item &it) { return static_cast<unsigned long>(it.count) * it.price; }

auto kind_of(const Item &it) { return it.name == "bread" ? Kind::Food : Kind::Tool; }

int main() {
  auto shelf = Shelf{{2, 3}, {}};
  shelf.items.push_back(make_item("hammer", 3, 1200));
  shelf.items.push_back(make_item("bread", 10, 250));
  shelf.items.push_back(make_item("saw", 1, 3000));
  auto slot = shelf.where;
  auto *cheapest = &shelf.items[0];
  for (auto &it : shelf.items) {
    if (it.price < cheapest->price) {
      cheapest = &it;
    }
  }
  auto p = &shelf.items[2];
  auto totals = std::map<std::string, unsigned long>{};
  for (const auto &it : shelf.items) {
    totals[it.name] = value_of(it);
  }
  for (const auto &entry : totals) {
    std::printf("%s=%lu\n", entry.first.c_str(), entry.second);
  }
  auto k = kind_of(*cheapest);
  std::printf("slot %d,%d cheapest %s food=%d last=%s\n", slot.row, slot.col, cheapest->name.c_str(),
              k == Kind::Food ? 1 : 0, p->name.c_str());
  return 0;
}
