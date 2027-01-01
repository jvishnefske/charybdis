#include <stdio.h>
#include "counter.h"

extern int history[4];

/* Same name as the helper in counter.c, different meaning. */
static int clamp(int v) {
  if (v < 0) {
    return 0;
  }
  return v;
}

int main(void) {
  int i;
  for (i = 0; i < 6; i++) {
    counter_add(clamp(i * 30 - 20));
  }
  printf("total=%d calls=%d\n", counter_total(), counter_calls());
  printf("history=%d,%d,%d,%d\n", history[0], history[1], history[2], history[3]);
  i = next_id();
  printf("ids=%d,%d\n", i, next_id());
  return counter_total() == 260 ? 0 : 1;
}
