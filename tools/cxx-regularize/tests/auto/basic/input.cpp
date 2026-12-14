#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

// Word statistics over a fixed sentence, written with auto everywhere.
auto count_vowels(const std::string &w) {
  auto n = 0;
  for (const auto c : w) {
    if (std::strchr("aeiou", c) != nullptr) {
      ++n;
    }
  }
  return n;
}

auto longest(const std::vector<std::string> &words) {
  auto best = std::string();
  for (const auto &w : words) {
    if (w.size() > best.size()) {
      best = w;
    }
  }
  return best;
}

int main() {
  const auto text = "the quick brown fox jumps over the lazy dog";
  auto words = std::vector<std::string>{};
  auto cur = std::string{};
  for (auto i = 0UL; i <= std::strlen(text); ++i) {
    if (text[i] == ' ' || text[i] == '\0') {
      words.push_back(cur);
      cur.clear();
    } else {
      cur += text[i];
    }
  }
  auto total = 0L;
  for (auto &w : words) {
    total += count_vowels(w);
  }
  auto n = words.size();
  auto ratio = static_cast<double>(total) / static_cast<double>(n);
  auto first = words.front().c_str();
  auto empty = words.empty();
  std::printf("%zu words, %ld vowels, %.3f per word\n", n, total, ratio);
  std::printf("longest: %s, first: %s, empty: %d\n", longest(words).c_str(), first, empty ? 1 : 0);
  return n == 9 ? 0 : 1;
}
