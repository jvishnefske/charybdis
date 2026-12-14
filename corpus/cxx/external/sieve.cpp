// In the style of the classic Sieve of Eratosthenes benchmark. Own code.
#include "charybdis.hpp"

constexpr std::size_t LIMIT = 10000UZ;

std::array<bool, LIMIT> sieve();

std::array<bool, LIMIT> sieve() {
  std::array<bool, LIMIT> prime = cb::array_repeat<bool, LIMIT>(true);
  prime[0UZ] = false;
  prime[1UZ] = false;
  std::size_t i = 2UZ;
  while (cb::mul(i, i) < LIMIT) {
    if (prime[i]) {
      std::size_t j = cb::mul(i, i);
      while (j < LIMIT) {
        prime[j] = false;
        j = cb::add(j, i);
      }
    }
    i = cb::add(i, 1UZ);
  }
  return prime;
}

int main() {
  const std::array<bool, LIMIT> prime = sieve();
  std::size_t count = 0UZ;
  std::uint64_t sum = 0UL;
  std::size_t largest = 0UZ;
  for (const std::size_t n : cb::range(0UZ, LIMIT)) {
    if (prime[n]) {
      if (count < 20UZ) {
        cb::print(n);
        cb::print(" ");
      }
      count = cb::add(count, 1UZ);
      sum = cb::add(sum, static_cast<std::uint64_t>(n));
      largest = n;
    }
  }
  cb::println("");
  cb::print("primes below 10000: ");
  cb::println(count);
  cb::print("their sum: ");
  cb::println(sum);
  cb::print("largest: ");
  cb::println(largest);
  return 0;
}
