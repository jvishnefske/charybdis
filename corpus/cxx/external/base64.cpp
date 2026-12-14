// In the style of the classic Base64 encoder (RFC 4648 alphabet, '=' padding). Own code.
#include "charybdis.hpp"

std::array<std::uint8_t, 64> make_alphabet();

std::vector<std::uint8_t> encode(const std::array<std::uint8_t, 64>& alphabet, std::span<const std::uint8_t> data);

void show(std::span<const std::uint8_t> codes);

std::array<std::uint8_t, 64> make_alphabet() {
  std::array<std::uint8_t, 64> a = cb::array_repeat<std::uint8_t, 64>(std::uint8_t{0});
  for (const std::uint8_t i : cb::range(std::uint8_t{0}, std::uint8_t{26})) {
    a[static_cast<std::size_t>(i)] = cb::add(std::uint8_t{65}, i);
    a[static_cast<std::size_t>(cb::add(i, std::uint8_t{26}))] = cb::add(std::uint8_t{97}, i);
  }
  for (const std::uint8_t i : cb::range(std::uint8_t{0}, std::uint8_t{10})) {
    a[static_cast<std::size_t>(cb::add(i, std::uint8_t{52}))] = cb::add(std::uint8_t{48}, i);
  }
  a[62UZ] = std::uint8_t{43};
  a[63UZ] = std::uint8_t{47};
  return a;
}

std::vector<std::uint8_t> encode(const std::array<std::uint8_t, 64>& alphabet, std::span<const std::uint8_t> data) {
  std::vector<std::uint8_t> out = std::vector<std::uint8_t>{};
  std::size_t i = 0UZ;
  while (i < data.size()) {
    const std::size_t left = cb::sub(data.size(), i);
    const std::uint32_t b0 = static_cast<std::uint32_t>(data[i]);
    const std::uint32_t b1 = left > 1UZ ? static_cast<std::uint32_t>(data[cb::add(i, 1UZ)]) : 0U;
    const std::uint32_t b2 = left > 2UZ ? static_cast<std::uint32_t>(data[cb::add(i, 2UZ)]) : 0U;
    const std::uint32_t w = cb::bit_or(cb::bit_or(cb::shl(b0, 16U), cb::shl(b1, 8U)), b2);
    out.push_back(alphabet[static_cast<std::size_t>(cb::bit_and(cb::shr(w, 18U), 63U))]);
    out.push_back(alphabet[static_cast<std::size_t>(cb::bit_and(cb::shr(w, 12U), 63U))]);
    if (left > 1UZ) {
      out.push_back(alphabet[static_cast<std::size_t>(cb::bit_and(cb::shr(w, 6U), 63U))]);
    } else {
      out.push_back(std::uint8_t{61});
    }
    if (left > 2UZ) {
      out.push_back(alphabet[static_cast<std::size_t>(cb::bit_and(w, 63U))]);
    } else {
      out.push_back(std::uint8_t{61});
    }
    i = cb::add(i, 3UZ);
  }
  return out;
}

void show(std::span<const std::uint8_t> codes) {
  cb::print(codes.size());
  cb::print(":");
  for (const std::uint8_t c : codes) {
    cb::print(" ");
    cb::print(c);
  }
  cb::println("");
}

int main() {
  const std::array<std::uint8_t, 64> alphabet = make_alphabet();
  cb::print("alphabet: ");
  show(alphabet);
  const std::array<std::uint8_t, 3> man = std::array<std::uint8_t, 3>{std::uint8_t{77}, std::uint8_t{97}, std::uint8_t{110}};
  const std::array<std::uint8_t, 2> ma = std::array<std::uint8_t, 2>{std::uint8_t{77}, std::uint8_t{97}};
  const std::array<std::uint8_t, 1> m = std::array<std::uint8_t, 1>{std::uint8_t{77}};
  const std::array<std::uint8_t, 6> bin = std::array<std::uint8_t, 6>{std::uint8_t{0}, std::uint8_t{255}, std::uint8_t{254}, std::uint8_t{16}, std::uint8_t{128}, std::uint8_t{63}};
  const std::vector<std::uint8_t> e1 = encode(alphabet, man);
  cb::print("Man -> ");
  show(e1);
  const std::vector<std::uint8_t> e2 = encode(alphabet, ma);
  cb::print("Ma -> ");
  show(e2);
  const std::vector<std::uint8_t> e3 = encode(alphabet, m);
  cb::print("M -> ");
  show(e3);
  const std::vector<std::uint8_t> e4 = encode(alphabet, bin);
  cb::print("bytes -> ");
  show(e4);
  const std::size_t n = e1.size();
  if (n != 4UZ || e1[0UZ] != std::uint8_t{84}) {
    return 1;
  }
  return 0;
}
