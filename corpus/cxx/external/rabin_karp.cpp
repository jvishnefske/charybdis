// In the style of the classic Rabin-Karp substring search (rolling polynomial hash, base 256 mod 101). Own code.
#include "charybdis.hpp"

std::uint32_t hash(std::span<const std::uint8_t> s);

bool same(std::span<const std::uint8_t> text, std::size_t at, std::span<const std::uint8_t> pat);

std::vector<std::size_t> search(std::span<const std::uint8_t> text, std::span<const std::uint8_t> pat);

std::uint32_t hash(std::span<const std::uint8_t> s) {
  std::uint32_t h = 0U;
  for (const std::uint8_t b : s) {
    h = cb::rem(cb::add(cb::mul(h, 256U), static_cast<std::uint32_t>(b)), 101U);
  }
  return h;
}

bool same(std::span<const std::uint8_t> text, std::size_t at, std::span<const std::uint8_t> pat) {
  for (const std::size_t i : cb::range(0UZ, pat.size())) {
    if (text[cb::add(at, i)] != pat[i]) {
      return false;
    }
  }
  return true;
}

std::vector<std::size_t> search(std::span<const std::uint8_t> text, std::span<const std::uint8_t> pat) {
  std::vector<std::size_t> hits = std::vector<std::size_t>{};
  const std::size_t m = pat.size();
  const std::size_t n = text.size();
  if (m == 0UZ || m > n) {
    return hits;
  }
  std::uint32_t high = 1U;
  std::size_t k = 1UZ;
  while (k < m) {
    high = cb::rem(cb::mul(high, 256U), 101U);
    k = cb::add(k, 1UZ);
  }
  const std::uint32_t target = hash(pat);
  std::uint32_t h = hash(text.first(m));
  std::size_t i = 0UZ;
  while (true) {
    if (h == target) {
      const bool eq = same(text, i, pat);
      if (eq) {
        hits.push_back(i);
      }
    }
    if (cb::add(i, m) >= n) {
      break;
    }
    const std::uint32_t out = cb::rem(cb::mul(static_cast<std::uint32_t>(text[i]), high), 101U);
    const std::uint32_t in_byte = static_cast<std::uint32_t>(text[cb::add(i, m)]);
    h = cb::rem(cb::add(cb::mul(cb::rem(cb::sub(cb::add(h, 101U), out), 101U), 256U), in_byte), 101U);
    i = cb::add(i, 1UZ);
  }
  return hits;
}

int main() {
  const std::array<std::uint8_t, 11> text = std::array<std::uint8_t, 11>{std::uint8_t{97}, std::uint8_t{98}, std::uint8_t{114}, std::uint8_t{97}, std::uint8_t{99}, std::uint8_t{97}, std::uint8_t{100}, std::uint8_t{97}, std::uint8_t{98}, std::uint8_t{114}, std::uint8_t{97}};
  const std::array<std::uint8_t, 4> abra = std::array<std::uint8_t, 4>{std::uint8_t{97}, std::uint8_t{98}, std::uint8_t{114}, std::uint8_t{97}};
  const std::array<std::uint8_t, 1> a = std::array<std::uint8_t, 1>{std::uint8_t{97}};
  const std::array<std::uint8_t, 3> cad = std::array<std::uint8_t, 3>{std::uint8_t{99}, std::uint8_t{97}, std::uint8_t{100}};
  const std::array<std::uint8_t, 3> xyz = std::array<std::uint8_t, 3>{std::uint8_t{120}, std::uint8_t{121}, std::uint8_t{122}};
  cb::print("hash(abracadabra) = ");
  cb::println(hash(text));
  const std::vector<std::size_t> h1 = search(text, abra);
  cb::print("abra:");
  for (const std::size_t p : h1) {
    cb::print(" ");
    cb::print(p);
  }
  cb::println("");
  const std::vector<std::size_t> h2 = search(text, a);
  cb::print("a:");
  for (const std::size_t p : h2) {
    cb::print(" ");
    cb::print(p);
  }
  cb::println("");
  const std::vector<std::size_t> h3 = search(text, cad);
  cb::print("cad:");
  for (const std::size_t p : h3) {
    cb::print(" ");
    cb::print(p);
  }
  cb::println("");
  const std::vector<std::size_t> h4 = search(text, xyz);
  cb::print("xyz: ");
  cb::println(h4.size());
  return cb::narrow<std::int32_t>(h1.size());
}
