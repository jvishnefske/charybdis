// In the style of the classic xorshift generators (Marsaglia 2003; xorshift64*). Own code.
#include "charybdis.hpp"

constexpr std::size_t BINS = 6UZ;

struct Rng {
  std::uint32_t s32;
  std::uint64_t s64;
};

std::uint32_t next32(Rng& r);

std::uint64_t next64star(Rng& r);

std::uint32_t next32(Rng& r) {
  std::uint32_t x = r.s32;
  x = cb::bit_xor(x, cb::shl(x, 13U));
  x = cb::bit_xor(x, cb::shr(x, 17U));
  x = cb::bit_xor(x, cb::shl(x, 5U));
  r.s32 = x;
  return x;
}

std::uint64_t next64star(Rng& r) {
  std::uint64_t x = r.s64;
  x = cb::bit_xor(x, cb::shr(x, 12UL));
  x = cb::bit_xor(x, cb::shl(x, 25UL));
  x = cb::bit_xor(x, cb::shr(x, 27UL));
  r.s64 = x;
  return cb::wrapping_mul(x, 2685821657736338717UL);
}

int main() {
  Rng rng = Rng{.s32 = 2463534242U, .s64 = 88172645463325252UL};
  cb::println("xorshift32:");
  for (const std::size_t i : cb::range(0UZ, 5UZ)) {
    cb::print(i);
    cb::print(" ");
    cb::println(next32(rng));
  }
  cb::println("xorshift64*:");
  for (const std::size_t i : cb::range(0UZ, 5UZ)) {
    cb::print(i);
    cb::print(" ");
    cb::println(next64star(rng));
  }
  std::array<std::uint32_t, BINS> hist = cb::array_repeat<std::uint32_t, BINS>(0U);
  for (const std::uint32_t i : cb::range(0U, 60000U)) {
    const std::uint32_t v = next32(rng);
    const std::size_t die = static_cast<std::size_t>(cb::rem(cb::bit_xor(v, i), 6U));
    hist[die] = cb::add(hist[die], 1U);
  }
  cb::print("dice:");
  for (const std::uint32_t h : hist) {
    cb::print(" ");
    cb::print(h);
  }
  cb::println("");
  const std::int32_t signed_view = static_cast<std::int32_t>(next32(rng));
  cb::print("as i32: ");
  cb::println(signed_view);
  return 0;
}
