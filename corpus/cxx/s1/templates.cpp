#include "charybdis.hpp"

// S1 function templates bounded by cb::Integer (the image is a generic fn
// with T: cb::Integer): arithmetic through the helpers, comparisons and
// printing inside the template, instantiated at several types.

template <cb::Integer T> T max_of(T a, T b);

template <cb::Integer T> T clamp_to(T x, T lo, T hi);

template <cb::Integer T> T gcd(T a, T b);

template <cb::Integer T> T power(T base, std::uint32_t exp);

template <cb::Integer T> void show(std::string_view label, T x);

template <cb::Integer T> T max_of(T a, T b) {
  return a > b ? a : b;
}

template <cb::Integer T> T clamp_to(T x, T lo, T hi) {
  if (x < lo) {
    return lo;
  }
  if (x > hi) {
    return hi;
  }
  return x;
}

template <cb::Integer T> T gcd(T a, T b) {
  T x = a;
  T y = b;
  const T zero = cb::sub(a, a);
  while (y != zero) {
    const T t = cb::rem(x, y);
    x = y;
    y = t;
  }
  return x;
}

template <cb::Integer T> T power(T base, std::uint32_t exp) {
  T r = cb::div(base, base);
  for (const std::uint32_t i : cb::range(0U, exp)) {
    r = cb::mul(r, base);
    if (i == 100U) {
      cb::println("long power");
    }
  }
  return r;
}

template <cb::Integer T> void show(std::string_view label, T x) {
  cb::print(label);
  cb::print(": ");
  cb::println(x);
}

int main() {
  show("max i32", max_of(-3, 7));
  show("max u8", max_of(std::uint8_t{200}, std::uint8_t{100}));
  show("max i64", max_of(-9000000000L, -9L));
  show("clamp", clamp_to(150, 0, 100));
  show("clamp u16", clamp_to(std::uint16_t{5}, std::uint16_t{10}, std::uint16_t{20}));
  show("gcd u64", gcd(1071UL, 462UL));
  show("gcd i32", gcd(-48, 18));
  show("gcd usize", gcd(84UZ, 36UZ));
  show("pow i64", power(3L, 30U));
  show("pow u8", power(std::uint8_t{2}, 7U));
  show("pow i8", power(std::int8_t{-2}, 7U));
  return 0;
}
