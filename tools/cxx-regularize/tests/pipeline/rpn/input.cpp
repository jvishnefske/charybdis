#include <cstdio>
#include <cstring>

// A reverse Polish calculator over a fixed stack, with characters used as
// numbers and an error path.
struct Stack {
  long values[16];
  int top;
};

bool push(Stack *s, long v) {
  if (s->top == 16) {
    return false;
  }
  s->values[s->top] = v;
  s->top = s->top + 1;
  return true;
}

long pop(Stack *s) {
  s->top = s->top - 1;
  return s->values[s->top];
}

int eval(const char *expr, long *result) {
  Stack st;
  st.top = 0;
  int len = std::strlen(expr);
  for (int i = 0; i < len; ++i) {
    char c = expr[i];
    if (c >= '0' && c <= '9') {
      push(&st, c - '0');
    } else if (c == '+' || c == '-' || c == '*') {
      if (st.top < 2) {
        return 1;
      }
      long b = pop(&st);
      long a = pop(&st);
      push(&st, c == '+' ? a + b : (c == '-' ? a - b : a * b));
    }
  }
  if (st.top != 1) {
    return 2;
  }
  *result = pop(&st);
  return 0;
}

int main() {
  const char *programs[4] = {"34+2*", "95-3-", "1+", "22*2*2*2*2*"};
  for (int i = 0; i < 4; ++i) {
    long r = 0;
    int err = eval(programs[i], &r);
    if (err != 0) {
      std::printf("%s: error %d\n", programs[i], err);
    } else {
      std::printf("%s = %ld\n", programs[i], r);
    }
  }
  return 0;
}
