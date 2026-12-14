#include "charybdis.hpp"
#include <cstring>

// A reverse Polish calculator over a fixed stack, with characters used as
// numbers and an error path.
struct Stack {
  std::array<std::int64_t, 16> values;
  std::int32_t top;
};

bool push(Stack &s, std::int64_t v) {
  if (s.top == 16) {
    return false;
  }
  s.values[static_cast<std::size_t>(s.top)] = v;
  s.top = cb::add(s.top, 1);
  return true;
}

std::int64_t pop(Stack &s) {
  s.top = cb::sub(s.top, 1);
  return s.values[static_cast<std::size_t>(s.top)];
}

std::int32_t eval(const char *expr, std::int64_t &result) {
  Stack st{};
  st.top = 0;
  const std::int32_t len = static_cast<std::int32_t>(std::strlen(expr));
  for (const std::int32_t i : cb::range(0, len)) {
    const std::int8_t c = static_cast<std::int8_t>(expr[i]);
    if (static_cast<std::int32_t>(c) >= '0' && static_cast<std::int32_t>(c) <= '9') {
      push(st, static_cast<std::int64_t>(cb::sub(static_cast<std::int32_t>(c), 48)));
    } else if (static_cast<std::int32_t>(c) == '+' || static_cast<std::int32_t>(c) == '-' || static_cast<std::int32_t>(c) == '*') {
      if (st.top < 2) {
        return 1;
      }
      const std::int64_t b = pop(st);
      const std::int64_t a = pop(st);
      push(st, static_cast<std::int32_t>(c) == '+' ? cb::add(a, b) : (static_cast<std::int32_t>(c) == '-' ? cb::sub(a, b) : cb::mul(a, b)));
    }
  }
  if (st.top != 1) {
    return 2;
  }
  result = pop(st);
  return 0;
}

int main() {
  const std::array<const char*, 4> programs = {"34+2*", "95-3-", "1+", "22*2*2*2*2*"};
  for (const std::int32_t i : cb::range(0, 4)) {
    std::int64_t r = 0;
    const std::int32_t err = eval(programs[static_cast<std::size_t>(i)], r);
    if (err != 0) {
      cb::print(programs[static_cast<std::size_t>(i)]);
      cb::print(": error ");
      cb::println(err);
    } else {
      cb::print(programs[static_cast<std::size_t>(i)]);
      cb::print(" = ");
      cb::println(r);
    }
  }
  return 0;
}
