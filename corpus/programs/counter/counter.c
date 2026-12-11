#include "counter.h"

static int total;
static int calls = 0;
int history[4];

static int clamp(int v) {
  if (v > 100) {
    return 100;
  }
  return v;
}

void counter_add(int n) {
  history[calls % 4] = n;
  total += clamp(n);
  calls++;
}

int counter_total(void) { return total; }

int counter_calls(void) { return calls; }

int next_id(void) {
  static int id = 41;
  id = id + 1;
  return id;
}
