#include "charybdis.hpp"
#include <cstdio>

struct Word {
  char text[8];
  int length;
};

// Character buffers and an array of records, by pointer and count.
int countVowels(std::span<const char> s, int n) {
  int c = 0;
  for (int i = 0; i < n; ++i) {
    char ch = s[i];
    if (ch == 'a' || ch == 'e' || ch == 'i' || ch == 'o' || ch == 'u') {
      ++c;
    }
  }
  return c;
}

int longest(std::span<const Word> words, int n) {
  int best = 0;
  for (int i = 1; i < n; ++i) {
    if (words[i].length > words[best].length) {
      best = i;
    }
  }
  return best;
}

int main() {
  Word words[3] = {{"apple", 5}, {"kiwi", 4}, {"banana", 6}};
  int b = longest(words, 3);
  std::printf("%s has %d vowels\n", words[b].text, countVowels(words[b].text, words[b].length));
  return 0;
}
