#include "charybdis.hpp"
#include <cstdio>
#include <iostream>

// Digits of a number: a char used as a number, one used as a character.
std::int32_t digit_sum(const char *s) {
  std::int32_t sum = 0;
  for (std::int32_t i = 0; s[i] != 0; ++i) {
    std::int8_t c = s[i];
    std::int8_t d = c - '0';
    sum = sum + d;
  }
  return sum;
}

int main() {
  char sep = ',';
  std::cout << digit_sum("12345") << sep << digit_sum("909") << "\n";
  std::int8_t step = 2;
  step += 3;
  std::printf("%d %c\n", step, 'x');
  return 0;
}
