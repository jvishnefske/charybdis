// In the style of the classic bubble sort exercise (with the early-exit flag). Own code.
#include "charybdis.hpp"

constexpr std::size_t N = 10UZ;

std::uint32_t bubble_sort(std::span<std::int32_t> a);

void show(std::span<const std::int32_t> a);

std::uint32_t bubble_sort(std::span<std::int32_t> a) {
  std::uint32_t swaps = 0U;
  std::size_t end = a.size();
  bool swapped = true;
  while (swapped && end > 1UZ) {
    swapped = false;
    for (const std::size_t j : cb::range(1UZ, end)) {
      const std::size_t i = cb::sub(j, 1UZ);
      if (a[i] > a[j]) {
        const std::int32_t t = a[i];
        a[i] = a[j];
        a[j] = t;
        swaps = cb::add(swaps, 1U);
        swapped = true;
      }
    }
    end = cb::sub(end, 1UZ);
  }
  return swaps;
}

void show(std::span<const std::int32_t> a) {
  for (const std::int32_t x : a) {
    cb::print(x);
    cb::print(" ");
  }
  cb::println("");
}

int main() {
  std::array<std::int32_t, N> a = std::array<std::int32_t, N>{5, -3, 9, 0, 12, -7, 4, 4, 1, 8};
  show(a);
  const std::uint32_t swaps = bubble_sort(a);
  show(a);
  cb::print("swaps: ");
  cb::println(swaps);
  for (const std::size_t i : cb::range(1UZ, N)) {
    if (a[cb::sub(i, 1UZ)] > a[i]) {
      return 1;
    }
  }
  return 0;
}
