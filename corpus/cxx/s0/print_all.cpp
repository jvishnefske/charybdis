#include "charybdis.hpp"

// cb::print and cb::println of every printable type: the nine integer types,
// bool, string literals (with escapes), std::string_view and std::string,
// from locals, fields, elements, parameters and temporaries.

struct Record {
  std::uint16_t code;
  bool ok;
  std::string label;
};

void show(const Record& r);

void show(const Record& r) {
  cb::print(r.code);
  cb::print(" ");
  cb::print(r.ok);
  cb::print(" ");
  cb::println(r.label);
}

int main() {
  cb::print(std::int8_t{-8});
  cb::print(" ");
  cb::println(std::int8_t{8});
  cb::print(std::int16_t{-16});
  cb::print(" ");
  cb::println(std::int16_t{16});
  cb::print(-32);
  cb::print(" ");
  cb::println(32);
  cb::print(-64L);
  cb::print(" ");
  cb::println(64L);
  cb::print(std::uint8_t{8});
  cb::print(" ");
  cb::println(std::uint8_t{80});
  cb::print(std::uint16_t{16});
  cb::print(" ");
  cb::println(std::uint16_t{1600});
  cb::print(32U);
  cb::print(" ");
  cb::println(3200U);
  cb::print(64UL);
  cb::print(" ");
  cb::println(6400UL);
  cb::print(7UZ);
  cb::print(" ");
  cb::println(700UZ);
  cb::print(true);
  cb::print(" ");
  cb::println(false);
  cb::print("literal");
  cb::println(" line");
  cb::println("escapes: \\ \" \t|");
  const std::string_view sv = "a view";
  cb::print(sv);
  cb::print(" / ");
  cb::println(sv);
  const std::string s = std::string{"a string"};
  cb::print(s);
  cb::print(" / ");
  cb::println(s);
  cb::println(std::string_view(s));
  const Record r = Record{.code = std::uint16_t{404}, .ok = false, .label = std::string{"not found"}};
  show(r);
  cb::println(r.label);
  const std::array<std::int8_t, 3> small = std::array<std::int8_t, 3>{std::int8_t{-1}, std::int8_t{0}, std::int8_t{1}};
  for (const std::int8_t x : small) {
    cb::print(x);
  }
  cb::println("");
  cb::println(small[0]);
  cb::println(cb::add(small[1], small[2]));
  cb::println(small.size() == 3UZ);
  cb::print("");
  cb::println("");
  return 0;
}
