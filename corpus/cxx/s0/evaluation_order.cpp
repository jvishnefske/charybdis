#include "charybdis.hpp"

// Programs that print from functions bind each call's result to a const
// local before combining it (§6.4), so the output order is the statement
// order in both languages. Short-circuit operators, ?: and assignment are
// sequenced and may mix calls with other effects.

std::int32_t traced(std::string_view name, std::int32_t v);

void push_traced(std::vector<std::int32_t>& log, std::int32_t v);

std::int32_t traced(std::string_view name, std::int32_t v) {
  cb::print(name);
  cb::print(" ");
  return v;
}

void push_traced(std::vector<std::int32_t>& log, std::int32_t v) {
  cb::print("push ");
  log.push_back(v);
}

int main() {
  const std::int32_t a = traced("a", 2);
  const std::int32_t b = traced("b", 3);
  const std::int32_t c = traced("c", 4);
  cb::println(cb::add(a, cb::mul(b, c)));
  const std::int32_t d = traced("d", 10);
  cb::println(cb::sub(d, 1));
  cb::println(traced("e", 1) > 0 && traced("f", 0) > 0);
  cb::println(traced("g", 1) > 0 || traced("h", 0) > 0);
  const std::int32_t pick = traced("i", 0) == 0 ? traced("j", 7) : traced("k", 8);
  cb::println(pick);
  std::array<std::int32_t, 3> arr = std::array<std::int32_t, 3>{0, 0, 0};
  arr[1] = traced("l", 5);
  cb::println(arr[1]);
  std::vector<std::int32_t> log = std::vector<std::int32_t>{};
  push_traced(log, 1);
  push_traced(log, 2);
  const std::int32_t x = traced("m", 3);
  push_traced(log, x);
  cb::println(log.size());
  std::int32_t total = 0;
  for (const std::int32_t v : log) {
    const std::int32_t t = traced("n", v);
    total = cb::add(total, t);
  }
  cb::println(total);
  return 0;
}
