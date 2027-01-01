#include "charybdis.hpp"
#include <cstdio>
#include <string>

// Arrays of strings and of C strings: elements constructed in order and
// destroyed in reverse in both forms.
struct Noisy {
  int id;
  ~Noisy() { std::printf("bye %d\n", id); }
};

int main() {
  std::array<const char*, 3> names = {"ada", "brian", "claude"};
  std::array<std::string, 3> greetings;
  for (int i = 0; i < 3; ++i) {
    greetings[i] = std::string("hi ") + names[i];
  }
  for (const std::string &g : greetings) {
    std::printf("%s\n", g.c_str());
  }
  {
    std::array<Noisy, 3> n = {{{1}, {2}, {3}}};
    std::printf("%d\n", n[1].id);
  }
  return 0;
}
