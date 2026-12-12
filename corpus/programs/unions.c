/* Unions and records defined inside records. Scylla has no unions, so this
 * program can never be regular; it is here for the stage before that: the
 * front end and the rewrite passes must carry it through unchanged
 * (zlib's ct_data and its static trees have exactly these shapes). */
#include <stdio.h>

union word {
  unsigned int i;
  unsigned char b[4];
};

typedef struct {
  int kind;
  union {
    unsigned short freq;
    unsigned short code;
  } fc;
  struct {
    short lo, hi;
  } range;
  enum { COLD, WARM = 5, HOT } heat;
} cell;

static const cell table[2] = {{1, {.freq = 12}, {-1, 9}, WARM},
                              {2, {.code = 7}, {3, 4}, HOT}};

static int counter = 0;

static int next(void) {
  counter += 3;
  return counter;
}

int main(void) {
  int n = 1;
  /* Side effects inside a union initializer, in order. */
  union word w = {.i = (unsigned)(n++ + next())};
  union word v = {.b = {1, 2, 3, 4}};
  cell c = {7, {258}, {(short)next(), (short)n++}, COLD};
  printf("%u %d %d\n", w.i, n, counter);
  printf("%d %d %d %d\n", v.b[0], v.b[1], v.b[2], v.b[3]);
  printf("%d %d %d %d %d\n", c.kind, c.fc.freq, c.range.lo, c.range.hi,
         (int)c.heat);
  printf("%d %d %d\n", table[0].fc.freq + table[1].fc.code, table[1].range.hi,
         (int)table[0].heat + (int)table[1].heat);
  printf("%d\n", (int)sizeof(cell));
  return (int)(w.i & 0x7f);
}
