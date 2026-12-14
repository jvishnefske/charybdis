#include <cstdio>
#include <string>

// Loops the pass refuses: each is kept and reported.
#define FOREVER for (;;)

int next_value(int &state) { return state > 0 ? state-- : 0; }

struct Noisy {
  int id;
  ~Noisy() { std::printf("~%d ", id); }
};

int main() {
  // The condition declares a variable.
  int state = 3;
  for (int round = 0; int v = next_value(state); ++round) {
    std::printf("r%d v%d ", round, v);
  }
  std::printf("\n");
  // The step names `step`, which the body redeclares, and the body has a
  // continue: the copied step would see the body's `step`.
  int step = 2;
  for (int i = 0; i < 9; i += step) {
    int step = 100;
    if (i == 2)
      continue;
    std::printf("i%d/%d ", i, step);
  }
  std::printf("\n");
  // A body variable with a destructor and a continue: the destructor runs
  // before the step in the for loop.
  int count = 0;
  for (int i = 0; i < 3; ++count, ++i) {
    Noisy guard{i};
    if (i == 1)
      continue;
    std::printf("c%d ", count);
  }
  std::printf("\n");
  // Written in a macro.
  int left = 2;
  FOREVER {
    if (left-- == 0)
      break;
    std::printf("left ");
  }
  std::printf("\n");
  return 0;
}
