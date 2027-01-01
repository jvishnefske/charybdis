#include "charybdis.hpp"

// S1 destructors (impl Drop): locals are destroyed at the end of their
// scope in reverse order of declaration, a loop body's local once per
// iteration, a temporary-free construction runs no extra destructor, and a
// struct's destructor body runs before its (single) destructor-bearing
// field's. No destructor-bearing value is copied or moved here: a moved-from
// C++ object is still destroyed, a moved Rust value is not.

struct Guard {
  std::int32_t id;
  Guard(std::int32_t id) : id(id) {}
  ~Guard() {
    cb::print("drop guard ");
    cb::println(this->id);
  }
};

struct Owner {
  std::uint8_t tag;
  Guard inner;
  Owner(std::uint8_t tag, std::int32_t id) : tag(tag), inner(Guard(id)) {}
  ~Owner() {
    cb::print("drop owner ");
    cb::println(this->tag);
  }
};

void use_guard(const Guard& g);

void scoped(std::int32_t base);

void use_guard(const Guard& g) {
  cb::print("using ");
  cb::println(g.id);
}

void scoped(std::int32_t base) {
  const Guard g = Guard(base);
  use_guard(g);
  cb::println("leaving scoped");
}

int main() {
  const Guard a = Guard(1);
  cb::println("after a");
  {
    const Guard b = Guard(2);
    use_guard(b);
    cb::println("end of block");
  }
  for (const std::int32_t i : cb::range(10, 13)) {
    const Guard g = Guard(i);
    if (i == 11) {
      cb::println("continue");
      continue;
    }
    use_guard(g);
  }
  scoped(20);
  const Owner o = Owner(std::uint8_t{7}, 30);
  use_guard(o.inner);
  const Guard c = Guard(3);
  use_guard(c);
  use_guard(a);
  cb::println("end of main");
  return 0;
}
