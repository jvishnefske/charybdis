#include "charybdis.hpp"
// Every declaration of the template gets the constraint; explicit
// template arguments, explicit instantiations and the address of a
// specialization all count as specializations.
#include <cstdio>

namespace bits {
template <cb::Integer T> int popcount(T v);
template <cb::Integer T> T rotl(T v, int s);
} // namespace bits

template <cb::Integer T> int bits::popcount(T v) {
  int n = 0;
  while (v != 0) {
    n += static_cast<int>(v & 1);
    v = static_cast<T>(v >> 1);
  }
  return n;
}

template <cb::Integer T> T bits::rotl(T v, int s) {
  const int w = static_cast<int>(sizeof(T) * 8);
  s %= w;
  if (s == 0) {
    return v;
  }
  return static_cast<T>((v << s) | (v >> (w - s)));
}

template int bits::popcount<unsigned short>(unsigned short);

int main() {
  std::printf("%d %d\n", bits::popcount(255U), bits::popcount<unsigned long>(1023));
  int (*pc)(unsigned char) = &bits::popcount<unsigned char>;
  std::printf("%d %d\n", pc(7), bits::popcount<unsigned short>(65535));
  std::printf("%u %lu\n", bits::rotl(0x80000001U, 1), bits::rotl<unsigned long>(1, 63));
  return 0;
}
