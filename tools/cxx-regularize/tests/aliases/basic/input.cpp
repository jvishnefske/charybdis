#include <cstddef>
#include <cstdio>
#include <string>
#include <vector>

// A grade book with the aliases ordinary code gives its types.
typedef unsigned int Score;
using Name = std::string;
using Index = std::size_t;
using Row = std::vector<Score>;

struct Student {
  Name name;
  Row scores;
};

using Book = std::vector<Student>;

Score total(const Row &r) {
  Score t = 0;
  for (Index i = 0; i < r.size(); ++i) {
    t += r[i];
  }
  return t;
}

const Student *best(const Book &b) {
  const Student *top = nullptr;
  Score top_total = 0;
  for (const Student &s : b) {
    const Score t = total(s.scores);
    if (top == nullptr || t > top_total) {
      top = &s;
      top_total = t;
    }
  }
  return top;
}

int main() {
  Book book;
  book.push_back(Student{Name("ada"), Row{90, 85, 77}});
  book.push_back(Student{Name("bob"), Row{60, 99, 95}});
  book.push_back(Student{"cy", {70, 70, 70}});
  for (const Student &s : book) {
    std::printf("%s %u\n", s.name.c_str(), total(s.scores));
  }
  const Student *b = best(book);
  std::printf("best %s, %zu students\n", b->name.c_str(), static_cast<Index>(book.size()));
  return 0;
}
