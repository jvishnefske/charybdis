#include "charybdis.hpp"
#include <iostream>

// What the pass leaves alone, each with its finding.
#define SHOW(x) printf("%d\n", x)

struct Temp {
  int v;
  explicit Temp(int v) : v(v) {}
  ~Temp() { cb::println("~Temp"); }
  int get() const { return v; }
};

int main() {
  int n = 42;
  char letter = 'q';
  double ratio = 0.5;
  unsigned char byte = 65;
  long long wide = 7;
  printf("%5d|\n", n);
  printf("%x\n", n);
  printf("%f\n", ratio);
  printf("%c\n", letter);
  printf("%lld\n", wide);
  int printed = printf("value %d\n", n);
  if (printf("") == 0) {
    cb::println("empty");
  }
  SHOW(n);
  printf("%d\n", Temp(5).get());
  putchar(letter);
  cb::print("\n");
  std::cout << ratio << "\n";
  std::cout << letter << "\n";
  std::cout << byte << "\n";
  std::cout << std::flush;
  std::cerr << "to stderr\n";
  cb::print("printed ");
  cb::println(printed);
  return 0;
}
