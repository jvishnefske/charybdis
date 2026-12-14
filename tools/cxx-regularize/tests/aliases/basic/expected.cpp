#include "charybdis.hpp"
#include <cstddef>
#include <cstdio>
#include <string>
#include <vector>

// A grade book with the aliases ordinary code gives its types.

struct Student {
  std::string name;
  std::vector<std::uint32_t> scores;
};

std::uint32_t total(const std::vector<std::uint32_t> &r) {
  std::uint32_t t = 0;
  for (std::size_t i = 0; i < r.size(); ++i) {
    t += r[i];
  }
  return t;
}

const Student *best(const std::vector<Student> &b) {
  const Student *top = nullptr;
  std::uint32_t top_total = 0;
  for (const Student &s : b) {
    const std::uint32_t t = total(s.scores);
    if (top == nullptr || t > top_total) {
      top = &s;
      top_total = t;
    }
  }
  return top;
}

int main() {
  std::vector<Student> book;
  book.push_back(Student{std::string("ada"), std::vector<std::uint32_t>{90, 85, 77}});
  book.push_back(Student{std::string("bob"), std::vector<std::uint32_t>{60, 99, 95}});
  book.push_back(Student{"cy", {70, 70, 70}});
  for (const Student &s : book) {
    std::printf("%s %u\n", s.name.c_str(), total(s.scores));
  }
  const Student *b = best(book);
  std::printf("best %s, %zu students\n", b->name.c_str(), static_cast<std::size_t>(book.size()));
  return 0;
}
