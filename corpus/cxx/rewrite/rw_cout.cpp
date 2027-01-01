// Rewrite target: iostream output. The rewriter must turn each
// `std::cout << a << b` chain into cb::print calls, `std::endl`, "\n" and
// '\n' into a newline print, a bool under std::boolalpha into
// cb::print(bool), `+=` on std::string into append, `+=` on integers into
// cb::add, and int/long/size_t into fixed-width types.
#include <iostream>
#include <string>
#include <vector>

int main() {
  std::vector<int> v = {5, 8, 13};
  std::string name = "fib";
  std::cout << "name: " << name << std::endl;
  for (size_t i = 0; i < v.size(); i++) {
    std::cout << i << " -> " << v[i] << "\n";
  }
  long total = 0;
  for (int x : v) {
    total += x;
  }
  std::cout << "total " << total << '\n';
  std::cout << std::boolalpha << "even? " << (total % 2 == 0) << std::endl;
  std::string greeting = "hi";
  greeting += ", ";
  greeting += name;
  std::cout << greeting << std::endl;
  return 0;
}
