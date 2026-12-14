#include "charybdis.hpp"

// S1 moves: std::move of vectors and strings into locals, by-value
// parameters and struct fields; a moved variable is never mentioned again.

struct Batch {
  std::uint32_t id;
  std::vector<std::int32_t> items;
};

std::int64_t consume(std::vector<std::int32_t> v);

Batch make_batch(std::uint32_t id, std::vector<std::int32_t> items);

std::string shout(std::string s);

std::int64_t consume(std::vector<std::int32_t> v) {
  std::int64_t t = 0L;
  for (const std::int32_t x : v) {
    t = cb::add(t, static_cast<std::int64_t>(x));
  }
  return t;
}

Batch make_batch(std::uint32_t id, std::vector<std::int32_t> items) {
  return Batch{.id = id, .items = std::move(items)};
}

std::string shout(std::string s) {
  s.append("!");
  return s;
}

int main() {
  std::vector<std::int32_t> v = std::vector<std::int32_t>{};
  for (const std::int32_t i : cb::range(1, 11)) {
    v.push_back(cb::mul(i, i));
  }
  std::vector<std::int32_t> w = std::move(v);
  w.push_back(-1);
  cb::println(w.size());
  const Batch b = make_batch(7U, std::move(w));
  cb::println(b.id);
  cb::println(b.items.size());
  const std::vector<std::int32_t> again = b.items;
  cb::println(consume(std::move(again)));
  std::vector<std::int32_t> fresh = std::vector<std::int32_t>(3UZ, 5);
  cb::println(consume(std::move(fresh)));
  std::string s = std::string{"hey"};
  s.append(" you");
  const std::string loud = shout(std::move(s));
  cb::println(loud);
  return 0;
}
