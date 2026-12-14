#include "charybdis.hpp"
// Statistics over a vector: the headers charybdis.hpp provides go, the
// others stay (reported).
#include <stdlib.h>
#include <algorithm>
#if 1
#include <cstring>
#endif

int main() {
  std::vector<int> v = {5, -3, 12, 0, 7};
  std::sort(v.begin(), v.end());
  cb::print("min ");
  cb::print(v.front());
  cb::print(" max ");
  cb::println(v.back());
  long total = 0;
  for (int x : v) {
    total += labs(x);
  }
  cb::print("abs total ");
  cb::println(total);
  std::string word = "regular";
  printf("%zu letters, strlen %zu\n", word.size(), strlen(word.c_str()));
  return 0;
}
