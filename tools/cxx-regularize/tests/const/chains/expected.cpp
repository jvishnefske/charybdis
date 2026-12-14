#include <cstdio>
#include <string>
#include <vector>

// A reference passed down a chain of helpers that only read it: the whole
// chain becomes const in one run, and so do the locals passed into it.
static int count_char(const std::string &s, char c) {
  int n = 0;
  for (char x : s) {
    if (x == c) {
      ++n;
    }
  }
  return n;
}

static int vowels(const std::string &s) {
  return count_char(s, 'a') + count_char(s, 'e') + count_char(s, 'i') + count_char(s, 'o') + count_char(s, 'u');
}

static int all_vowels(std::vector<std::string> &words) {
  int t = 0;
  for (std::string &w : words) {
    t += vowels(w);
  }
  return t;
}

static int longest(const std::vector<std::string> &words) {
  unsigned long best = 0;
  for (unsigned long i = 0; i < words.size(); ++i) {
    if (words[i].size() > best) {
      best = words[i].size();
    }
  }
  return static_cast<int>(best);
}

int main() {
  std::vector<std::string> words = {"regular", "cplusplus", "is", "readable"};
  const std::string extra = "aeiou";
  const int v = vowels(extra);
  std::printf("%d %d %d\n", all_vowels(words), longest(words), v);
  return 0;
}
