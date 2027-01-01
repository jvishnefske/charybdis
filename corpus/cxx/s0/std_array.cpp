#include "charybdis.hpp"

// std::array: literals, cb::array_repeat, indexing and assignment through
// an index, size(), arrays of arrays, arrays as by-value parameters and
// return values (copies).

std::array<std::int32_t, 4> reversed(std::array<std::int32_t, 4> a);

std::int32_t trace(const std::array<std::array<std::int32_t, 3>, 3>& m);

std::array<std::int32_t, 4> reversed(std::array<std::int32_t, 4> a) {
  std::size_t i = 0UZ;
  std::size_t j = cb::sub(a.size(), 1UZ);
  while (i < j) {
    const std::int32_t t = a[i];
    a[i] = a[j];
    a[j] = t;
    i = cb::add(i, 1UZ);
    j = cb::sub(j, 1UZ);
  }
  return a;
}

std::int32_t trace(const std::array<std::array<std::int32_t, 3>, 3>& m) {
  std::int32_t t = 0;
  for (const std::size_t i : cb::range(0UZ, 3UZ)) {
    t = cb::add(t, m[i][i]);
  }
  return t;
}

int main() {
  const std::array<std::int32_t, 4> a = std::array<std::int32_t, 4>{1, 2, 3, 4};
  const std::array<std::int32_t, 4> r = reversed(a);
  for (const std::int32_t x : r) {
    cb::print(x);
  }
  cb::println("");
  cb::println(a[0]);
  cb::println(a.size());
  std::array<std::uint8_t, 6> zeros = cb::array_repeat<std::uint8_t, 6>(std::uint8_t{0});
  for (const std::size_t i : cb::range(0UZ, zeros.size())) {
    zeros[i] = static_cast<std::uint8_t>(cb::mul(i, 40UZ));
  }
  for (const std::uint8_t z : zeros) {
    cb::print(z);
    cb::print(" ");
  }
  cb::println("");
  std::array<std::array<std::int32_t, 3>, 3> m = cb::array_repeat<std::array<std::int32_t, 3>, 3>(cb::array_repeat<std::int32_t, 3>(0));
  for (const std::size_t i : cb::range(0UZ, 3UZ)) {
    for (const std::size_t j : cb::range(0UZ, 3UZ)) {
      m[i][j] = cb::sub(cb::mul(static_cast<std::int32_t>(i), 3), static_cast<std::int32_t>(j));
    }
  }
  cb::println(trace(m));
  const std::array<std::array<std::int32_t, 3>, 3> m2 = m;
  m[1][1] = 1000;
  cb::println(trace(m));
  cb::println(trace(m2));
  const std::array<bool, 3> flags = std::array<bool, 3>{true, false, true};
  std::int32_t on = 0;
  for (const bool f : flags) {
    if (f) {
      on = cb::add(on, 1);
    }
  }
  cb::println(on);
  const std::array<std::int64_t, 2> pair = std::array<std::int64_t, 2>{-1L, 9000000000L};
  cb::println(cb::add(pair[0], pair[1]));
  return 0;
}
