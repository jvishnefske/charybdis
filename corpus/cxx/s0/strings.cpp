#include "charybdis.hpp"

// std::string_view and std::string, the minimal part of the subset:
// literals, view locals from literals, view parameters, std::string from a
// literal or a view, append, size, empty, std::string_view(s), printing.

void greet(std::string_view name);

std::string repeat(std::string_view s, std::size_t n);

std::size_t total_len(std::string_view a, std::string_view b);

void greet(std::string_view name) {
  cb::print("hello, ");
  cb::print(name);
  cb::println("!");
}

std::string repeat(std::string_view s, std::size_t n) {
  std::string out = std::string{""};
  for (const std::size_t i : cb::range(0UZ, n)) {
    if (i > 0UZ) {
      out.append("-");
    }
    out.append(s);
  }
  return out;
}

std::size_t total_len(std::string_view a, std::string_view b) {
  return cb::add(a.size(), b.size());
}

int main() {
  const std::string_view word = "regular";
  greet(word);
  greet("world");
  cb::println(word.size());
  std::string s = std::string{word};
  s.append(" C++");
  cb::println(s);
  cb::println(s.size());
  const std::string copy = s;
  s.append(" and Rust");
  cb::println(s);
  cb::println(copy);
  greet(std::string_view(copy));
  const std::string r = repeat("ab", 4UZ);
  cb::println(r);
  cb::println(r.size());
  cb::println(repeat("x", 0UZ).empty());
  cb::println(total_len(word, std::string_view(r)));
  const std::string_view escaped = "tab\there \"quoted\" back\\slash";
  cb::println(escaped);
  cb::println(escaped.size());
  cb::print("no newline, ");
  cb::print(std::string{"then one"});
  cb::print("\n");
  std::vector<std::string> names = std::vector<std::string>{};
  names.push_back(std::string{"ada"});
  names.push_back(std::string{"grace"});
  names[1].append(" hopper");
  for (const std::string& n : names) {
    greet(std::string_view(n));
  }
  return 0;
}
