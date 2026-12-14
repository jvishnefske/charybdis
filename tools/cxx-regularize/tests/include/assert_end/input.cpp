#include <cassert>
#include <iostream>
#include <vector>

// An assert that fails, and a library call that throws without a catch:
// both end the process without flushing stdout. Output calls are kept.
int sum(const std::vector<int> &v) {
  int s = 0;
  for (int x : v) {
    s += x;
  }
  return s;
}

int main() {
  std::vector<int> v = {1, 2, 3};
  std::cout << "sum " << sum(v) << std::endl;
  std::cout << "third " << v.at(2) << "\n";
  assert(sum(v) == 7);
  std::cout << "not reached\n";
  return 0;
}
