#include "charybdis.hpp"
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

// Word statistics over a fixed sentence, written with auto everywhere.
std::int32_t count_vowels(const std::string &w) {
  std::int32_t n = 0;
  for (const char c : w) {
    if (std::strchr("aeiou", c) != nullptr) {
      ++n;
    }
  }
  return n;
}

std::string longest(const std::vector<std::string> &words) {
  std::string best = std::string();
  for (const std::string &w : words) {
    if (w.size() > best.size()) {
      best = w;
    }
  }
  return best;
}

int main() {
  const auto text = "the quick brown fox jumps over the lazy dog";
  std::vector<std::string> words = std::vector<std::string>{};
  std::string cur = std::string{};
  for (std::uint64_t i = 0UL; i <= std::strlen(text); ++i) {
    if (text[i] == ' ' || text[i] == '\0') {
      words.push_back(cur);
      cur.clear();
    } else {
      cur += text[i];
    }
  }
  std::int64_t total = 0L;
  for (std::string &w : words) {
    total += count_vowels(w);
  }
  std::size_t n = words.size();
  double ratio = static_cast<double>(total) / static_cast<double>(n);
  const char* first = words.front().c_str();
  bool empty = words.empty();
  std::printf("%zu words, %ld vowels, %.3f per word\n", n, total, ratio);
  std::printf("longest: %s, first: %s, empty: %d\n", longest(words).c_str(), first, empty ? 1 : 0);
  return n == 9 ? 0 : 1;
}
