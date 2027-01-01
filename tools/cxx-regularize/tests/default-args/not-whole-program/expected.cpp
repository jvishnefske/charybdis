// Without whole-program knowledge, a function with external linkage may be
// called from another translation unit that relies on its defaults: the
// calls here are written out, the defaults stay. Functions with internal
// linkage lose their defaults.
#include <cstdio>

int repeat(int n, int times = 2) { return n * times; }

static int inner(int n, int times) { return n * times; }

namespace {
int hidden(int n) { return n + 1; }
} // namespace

int api() { return repeat(4, 2) + inner(1, 3) + hidden(5); }
