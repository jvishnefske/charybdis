#include "charybdis.hpp"

// std::vector of integers: literal, empty and repeat construction,
// push_back (reading the receiver in the argument), size, empty, pop_back,
// clear, indexing and assignment through an index, copies (Clone) that are
// independent, vectors as by-value parameters and return values.

std::vector<std::uint64_t> fib_table(std::size_t n);

std::int32_t total(std::vector<std::int32_t> v);

void print_all(std::span<const std::int32_t> v);

std::vector<std::uint64_t> fib_table(std::size_t n) {
  std::vector<std::uint64_t> t = std::vector<std::uint64_t>{0UL, 1UL};
  while (t.size() < n) {
    const std::size_t k = t.size();
    t.push_back(cb::add(t[cb::sub(k, 1UZ)], t[cb::sub(k, 2UZ)]));
  }
  return t;
}

std::int32_t total(std::vector<std::int32_t> v) {
  std::int32_t s = 0;
  while (!v.empty()) {
    const std::size_t last = cb::sub(v.size(), 1UZ);
    s = cb::add(s, v[last]);
    v.pop_back();
  }
  return s;
}

void print_all(std::span<const std::int32_t> v) {
  cb::print("[");
  for (const std::size_t i : cb::range(0UZ, v.size())) {
    if (i > 0UZ) {
      cb::print(" ");
    }
    cb::print(v[i]);
  }
  cb::println("]");
}

int main() {
  std::vector<std::int32_t> v = std::vector<std::int32_t>{3, 1, 4};
  print_all(v);
  cb::println(v.size());
  cb::println(v.empty());
  v.push_back(1);
  v.push_back(5);
  v.push_back(cb::narrow<std::int32_t>(v.size()));
  print_all(v);
  v[0] = cb::mul(v[0], 10);
  print_all(v);
  const std::vector<std::int32_t> snapshot = v;
  v.pop_back();
  v.pop_back();
  print_all(v);
  print_all(snapshot);
  cb::println(total(snapshot));
  cb::println(snapshot.size());
  v.clear();
  cb::println(v.empty());
  cb::println(v.size());
  const std::vector<std::int32_t> sevens = std::vector<std::int32_t>(4UZ, 7);
  print_all(sevens);
  std::vector<std::int32_t> grow = std::vector<std::int32_t>{};
  for (const std::int32_t i : cb::range(0, 20)) {
    grow.push_back(cb::mul(i, i));
  }
  cb::println(grow.size());
  cb::println(grow[19]);
  cb::println(total(grow));
  const std::vector<std::uint64_t> fibs = fib_table(50UZ);
  cb::println(fibs[49]);
  std::vector<std::vector<std::int32_t>> rows = std::vector<std::vector<std::int32_t>>{};
  for (const std::int32_t r : cb::range(1, 4)) {
    rows.push_back(std::vector<std::int32_t>(cb::narrow<std::size_t>(r), r));
  }
  rows[0].push_back(-1);
  for (const std::vector<std::int32_t>& row : rows) {
    print_all(row);
  }
  return cb::narrow<std::int32_t>(grow.size());
}
