#include "charybdis.hpp"
// Without whole-program knowledge, a template with external linkage may be
// instantiated elsewhere (an explicit instantiation another translation
// unit links against carries the constraint in its mangled name): kept.
// Templates with internal linkage are constrained.
#include <cstdint>

template <typename T> T absOf(T v) { return v < 0 ? -v : v; }

namespace {
template <cb::Integer T> T signOf(T v) { return v < 0 ? -1 : (v > 0 ? 1 : 0); }
} // namespace

static std::int64_t mixed(std::int64_t a) { return absOf(a) + signOf(a) + signOf(std::int32_t{-4}); }

std::int64_t api(std::int64_t a) { return mixed(a); }
