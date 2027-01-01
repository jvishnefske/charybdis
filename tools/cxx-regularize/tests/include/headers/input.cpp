// Statistics over a vector: the headers charybdis.hpp provides go, the
// others stay (reported).
#include <stdio.h>
#include <stdlib.h>
#include <vector>
#include <algorithm>
#include <string>  // names
#include <iostream>
#if 1
#include <cstring>
#endif

int main() {
  std::vector<int> v = {5, -3, 12, 0, 7};
  std::sort(v.begin(), v.end());
  std::cout << "min " << v.front() << " max " << v.back() << "\n";
  long total = 0;
  for (int x : v) {
    total += labs(x);
  }
  printf("abs total %ld\n", total);
  std::string word = "regular";
  printf("%zu letters, strlen %zu\n", word.size(), strlen(word.c_str()));
  return 0;
}
