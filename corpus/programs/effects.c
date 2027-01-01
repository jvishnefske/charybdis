/* Side effects inside expressions: the cases the hoisting pass exists for. */
#include <stdio.h>

static int calls;

static int next(void) {
  calls++;
  return calls * 3;
}

static int sum_until(const int *a, int n) {
  int i = 0;
  int s = 0;
  int v;
  while ((v = a[i++]) != 0 && i <= n) {
    s += v;
  }
  return s;
}

int main(void) {
  int a[6] = { 4, 8, 15, 16, 0, 23 };
  int i = 0;
  int j = 5;
  int x = a[i++] + a[j];
  i++;
  int y = (i > 1 && a[i++] > 10) ? a[j--] : -1;
  int z;
  a[next() % 6] += 100;
  z = i++ + next();
  for (i = 0; i < 6 && a[i++] < 100; ) {
    j += i;
  }
  do {
    j--;
  } while (j-- > 10);
  printf("x=%d y=%d z=%d i=%d j=%d\n", x, y, z, i, j);
  printf("a=%d,%d,%d,%d calls=%d\n", a[0], a[1], a[2], a[3], calls);
  printf("sum=%d\n", sum_until(a, 6));
  return (x + y + z) % 7;
}
