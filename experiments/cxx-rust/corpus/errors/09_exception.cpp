#include "slice_rt.hpp"
int main() {
  try {
    throw 1;
  } catch (int) {
  }
  return 0;
}
