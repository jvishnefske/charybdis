#include <cstdio>

// A small inventory: an array of records, a pointer+length helper, an out
// parameter, and the usual loops.
struct Item {
  int id;
  unsigned quantity;
  long price_cents;
};

long total_value(const Item *items, unsigned long n) {
  long total = 0;
  for (unsigned long i = 0; i < n; ++i) {
    total += items[i].price_cents * items[i].quantity;
  }
  return total;
}

void find_cheapest(const Item *items, unsigned long n, int *out_id) {
  long best = items[0].price_cents;
  *out_id = items[0].id;
  for (unsigned long i = 1; i < n; i++) {
    if (items[i].price_cents < best) {
      best = items[i].price_cents;
      *out_id = items[i].id;
    }
  }
}

int restock(Item *items, unsigned long n, unsigned threshold) {
  int changed = 0;
  for (unsigned long i = 0; i < n; ++i) {
    if (items[i].quantity < threshold) {
      items[i].quantity += 10;
      changed++;
    }
  }
  return changed;
}

int main() {
  Item stock[4] = {{1, 3, 1999}, {2, 0, 450}, {3, 12, 12500}, {4, 7, 99}};
  int cheapest;
  find_cheapest(stock, 4, &cheapest);
  std::printf("value %ld cheapest %d\n", total_value(stock, 4), cheapest);
  int n = restock(stock, 4, 5);
  std::printf("restocked %d, value now %ld\n", n, total_value(stock, 4));
  return 0;
}
