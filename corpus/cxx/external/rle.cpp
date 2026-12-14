// In the style of the classic run-length encoding exercise (encode, decode, compare). Own code.
#include "charybdis.hpp"

constexpr std::size_t N = 20UZ;

struct Run {
  std::uint8_t value;
  std::uint32_t count;
};

std::vector<Run> encode(std::span<const std::uint8_t> data);

std::vector<std::uint8_t> decode(const std::vector<Run>& runs);

std::vector<Run> encode(std::span<const std::uint8_t> data) {
  std::vector<Run> runs = std::vector<Run>{};
  for (const std::uint8_t b : data) {
    const std::size_t n = runs.size();
    if (n > 0UZ && runs[cb::sub(n, 1UZ)].value == b) {
      runs[cb::sub(n, 1UZ)].count = cb::add(runs[cb::sub(n, 1UZ)].count, 1U);
    } else {
      runs.push_back(Run{.value = b, .count = 1U});
    }
  }
  return runs;
}

std::vector<std::uint8_t> decode(const std::vector<Run>& runs) {
  std::vector<std::uint8_t> out = std::vector<std::uint8_t>{};
  for (const Run& r : runs) {
    std::uint32_t k = 0U;
    while (k < r.count) {
      out.push_back(r.value);
      k = cb::add(k, 1U);
    }
  }
  return out;
}

int main() {
  const std::array<std::uint8_t, N> data = std::array<std::uint8_t, N>{std::uint8_t{87}, std::uint8_t{87}, std::uint8_t{87}, std::uint8_t{87}, std::uint8_t{66}, std::uint8_t{87}, std::uint8_t{87}, std::uint8_t{87}, std::uint8_t{66}, std::uint8_t{66}, std::uint8_t{66}, std::uint8_t{0}, std::uint8_t{0}, std::uint8_t{255}, std::uint8_t{87}, std::uint8_t{87}, std::uint8_t{87}, std::uint8_t{87}, std::uint8_t{87}, std::uint8_t{87}};
  const std::vector<Run> runs = encode(data);
  cb::print("runs: ");
  cb::println(runs.size());
  for (const Run& r : runs) {
    cb::print(r.count);
    cb::print("x");
    cb::print(r.value);
    cb::print(" ");
  }
  cb::println("");
  const std::vector<std::uint8_t> back = decode(runs);
  if (back.size() != N) {
    return 1;
  }
  for (const std::size_t i : cb::range(0UZ, N)) {
    if (back[i] != data[i]) {
      return 2;
    }
  }
  cb::println("round trip ok");
  const std::vector<std::uint8_t> nothing = std::vector<std::uint8_t>{};
  const std::vector<Run> none = encode(nothing);
  cb::print("empty input runs: ");
  cb::println(none.size());
  return 0;
}
