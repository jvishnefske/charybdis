// Without whole-program knowledge, a function with external linkage may be
// called from another translation unit that relies on its defaults: the
// calls here are written out, the defaults stay. Functions with internal
// linkage lose their defaults.
#include <cstdio>

int repeat(int n, int times = 2) { return n * times; }

static int inner(int n, int times = 3) { return n * times; }

namespace {
int hidden(int n = 5) { return n + 1; }
} // namespace

int api() { return repeat(4) + inner(1) + hidden(); }
