#include "charybdis.hpp"
#include <cstdio>

#define AS_INT(x) ((int)(x))

// Refused: C-style casts between pointer types (they may be
// reinterpret_cast or const_cast), conversions to long long (no
// fixed-width name), casts written in a macro.
int main() {
  int value = 0x01020304;
  unsigned char *bytes = (unsigned char *)&value;
  const char *msg = "hi";
  char *mutable_msg = (char *)msg;
  long long wide = value;
  int via_macro = AS_INT(2.5);
  std::printf("%d %c %lld %d\n", static_cast<std::int32_t>(bytes[0]), static_cast<std::int32_t>(mutable_msg[0]), wide, via_macro);
  return 0;
}
