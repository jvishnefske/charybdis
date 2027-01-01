#include <cstdio>

// continue in a while loop must still run the step.
int main() {
  // A plain continue, and one inside a switch: both belong to the loop.
  {
    int i = 0;
    while (i <= 8) {
      if (i == 4)
        { i += 2; continue; }
      switch (i % 3) {
      case 0:
        { i += 2; continue; }
      default:
        break;
      }
      std::printf("i%d ", i);
      i += 2;
    }
  }
  std::printf("\n");
  // A continue in a nested while loop belongs to that loop.
  {
    int i = 0, j = 10;
    while (i < j) {
      {
        int k = 0;
        while (k < 3) {
          ++k;
          if (k == 2)
            continue;
          std::printf("k%d ", k);
        }
        if (i % 2 == 1) {
          { i++; j--; continue; }
        }
        std::printf("(%d %d) ", i, j);
      }
      i++;
      j--;
    }
  }
  std::printf("\n");
  // A loop with a continue but no step.
  int n = 0;
  {
    while (n < 6) {
      ++n;
      if (n == 3)
        continue;
      std::printf("n%d ", n);
    }
  }
  std::printf("\n");
  return 0;
}
