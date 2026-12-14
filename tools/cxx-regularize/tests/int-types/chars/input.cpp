#include <cstdio>
#include <iostream>

// Digits of a number: a char used as a number, one used as a character.
int digit_sum(const char *s) {
  int sum = 0;
  for (int i = 0; s[i] != 0; ++i) {
    char c = s[i];
    char d = c - '0';
    sum = sum + d;
  }
  return sum;
}

int main() {
  char sep = ',';
  std::cout << digit_sum("12345") << sep << digit_sum("909") << "\n";
  char step = 2;
  step += 3;
  std::printf("%d %c\n", step, 'x');
  return 0;
}
