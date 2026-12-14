// In the style of the classic insertion sort exercise (shifting, not swapping). Own code.
#include "charybdis.hpp"

constexpr std::size_t N = 12UZ;

void insertion_sort(std::span<std::uint16_t> a);

bool is_sorted(std::span<const std::uint16_t> a);

void insertion_sort(std::span<std::uint16_t> a) {
  for (const std::size_t i : cb::range(1UZ, a.size())) {
    const std::uint16_t key = a[i];
    std::size_t j = i;
    while (j > 0UZ && a[cb::sub(j, 1UZ)] > key) {
      a[j] = a[cb::sub(j, 1UZ)];
      j = cb::sub(j, 1UZ);
    }
    a[j] = key;
  }
}

bool is_sorted(std::span<const std::uint16_t> a) {
  for (const std::size_t i : cb::range(1UZ, a.size())) {
    if (a[cb::sub(i, 1UZ)] > a[i]) {
      return false;
    }
  }
  return true;
}

int main() {
  std::array<std::uint16_t, N> a = std::array<std::uint16_t, N>{std::uint16_t{512}, std::uint16_t{3}, std::uint16_t{65535}, std::uint16_t{77}, std::uint16_t{0}, std::uint16_t{1024}, std::uint16_t{3}, std::uint16_t{900}, std::uint16_t{42}, std::uint16_t{8}, std::uint16_t{31337}, std::uint16_t{1}};
  cb::print("sorted before: ");
  cb::println(is_sorted(a));
  insertion_sort(a);
  for (const std::uint16_t x : a) {
    cb::print(x);
    cb::print(" ");
  }
  cb::println("");
  cb::print("sorted after: ");
  cb::println(is_sorted(a));
  std::vector<std::uint16_t> v = std::vector<std::uint16_t>{};
  std::uint16_t x = std::uint16_t{7};
  for (const std::size_t i : cb::range(0UZ, 20UZ)) {
    x = cb::rem(cb::wrapping_add(cb::wrapping_mul(x, std::uint16_t{31}), static_cast<std::uint16_t>(i)), std::uint16_t{1000});
    v.push_back(x);
  }
  insertion_sort(v);
  cb::print("v: ");
  for (const std::uint16_t y : v) {
    cb::print(y);
    cb::print(" ");
  }
  cb::println("");
  const bool ok = is_sorted(v);
  if (ok) {
    return 0;
  }
  return 1;
}
