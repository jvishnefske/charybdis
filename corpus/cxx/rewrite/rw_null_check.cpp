// Rewrite target: nullable pointer parameters checked against NULL /
// nullptr. The rewriter must turn a `const T*` parameter that is checked
// for null into std::optional<T> (a copy: Config is two integers), the
// nullable `const char*` into std::optional<std::string_view>, a `T*` that
// is checked and written through into a T& plus a bool "present" flag,
// and the `NULL` / `nullptr` arguments into std::nullopt / false. Exit
// code 2.
#include <cstddef>
#include <cstdio>

struct Config {
  int retries;
  int timeout;
};

int effective_timeout(const Config *c) {
  if (c == nullptr) {
    return 30;
  }
  return c->timeout * (c->retries + 1);
}

void bump(int *counter) {
  if (counter != NULL) {
    *counter += 1;
  }
}

int length_or_zero(const char *s) {
  if (!s) {
    return 0;
  }
  int n = 0;
  while (s[n] != '\0') {
    n++;
  }
  return n;
}

int main() {
  Config c = {2, 10};
  printf("timeout %d\n", effective_timeout(&c));
  printf("timeout %d\n", effective_timeout(nullptr));
  int hits = 0;
  bump(&hits);
  bump(NULL);
  bump(&hits);
  printf("hits %d\n", hits);
  printf("len %d\n", length_or_zero("abcde"));
  printf("len %d\n", length_or_zero(nullptr));
  return hits;
}
