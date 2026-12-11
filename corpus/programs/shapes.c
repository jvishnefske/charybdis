/* Structs by tag, an enum used as a number, switch fall-through, character
   literals and a partial initializer. */
#include <stdio.h>

enum kind { CIRCLE, SQUARE, TRIANGLE, KIND_COUNT };

struct shape {
  enum kind kind;
  int size;
  int tags[3];
};

static int sides(struct shape *s) {
  int n = 0;
  switch (s->kind) {
    case TRIANGLE:
      n += 3;
      break;
    case SQUARE:
      n += 1;
    case CIRCLE:
      n += s->kind;
      if (s->size > 5) {
        break;
      }
      n += 10;
      break;
  }
  return n;
}

static int grade(int score) {
  switch (score / 10) {
    case 10:
    case 9:
      return 'A';
    case 8:
      return 'B';
    default:
      return 'F';
  }
}

int main(void) {
  struct shape shapes[KIND_COUNT] = { { CIRCLE, 2 }, { SQUARE, 9 }, { TRIANGLE, 4, { 7 } } };
  int i;
  int total = 0;
  for (i = 0; i < KIND_COUNT; i++) {
    total += sides(&shapes[i]) * (i + 1);
    printf("shape %d: sides=%d tag=%d\n", i, sides(&shapes[i]), shapes[i].tags[0]);
  }
  printf("grades: %c%c%c\n", grade(95), grade(81), grade(12));
  printf("total=%d\n", total);
  return total == 23 ? 0 : 1;
}
