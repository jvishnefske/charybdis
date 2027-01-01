#include "slice_rt.hpp"

void insertion_sort(std::vector<std::int32_t>& a) {
  const std::size_t n = a.size();
  std::size_t i = 1;
  while (i < n) {
    const std::int32_t key = a[i];
    std::size_t j = i;
    while (j > 0 && a[j - 1] > key) {
      a[j] = a[j - 1];
      j = j - 1;
    }
    a[j] = key;
    i = i + 1;
  }
}

int main() {
  std::vector<std::int32_t> data = std::vector<std::int32_t>{42, 7, 19, 3, 25, 11, 8};
  insertion_sort(data);
  std::int32_t hash = 0;
  for (std::size_t i = 0; i < data.size(); ++i) {
    hash = (hash * 31 + data[i]) % 1000003;
  }
  slice_rt::println(hash);
  return 0;
}
