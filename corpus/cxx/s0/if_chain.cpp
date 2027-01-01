#include "charybdis.hpp"

// if / else if / else chains, nested ifs, and early returns.

std::int32_t classify(std::int32_t n);

std::int32_t sign(std::int64_t n);

void fizzbuzz(std::int32_t n);

std::int32_t classify(std::int32_t n) {
  if (n < 0) {
    return -1;
  } else if (n == 0) {
    return 0;
  } else if (n < 10) {
    return 1;
  } else if (n < 100) {
    return 2;
  } else {
    return 3;
  }
}

std::int32_t sign(std::int64_t n) {
  if (n > 0L) {
    return 1;
  }
  if (n < 0L) {
    return -1;
  }
  return 0;
}

void fizzbuzz(std::int32_t n) {
  if (cb::rem(n, 15) == 0) {
    cb::print("FizzBuzz");
  } else if (cb::rem(n, 3) == 0) {
    cb::print("Fizz");
  } else if (cb::rem(n, 5) == 0) {
    cb::print("Buzz");
  } else {
    cb::print(n);
  }
}

int main() {
  cb::println(classify(-5));
  cb::println(classify(0));
  cb::println(classify(7));
  cb::println(classify(42));
  cb::println(classify(1000));
  cb::println(sign(-9000000000L));
  cb::println(sign(0L));
  cb::println(sign(3L));
  for (const std::int32_t i : cb::range(1, 16)) {
    fizzbuzz(i);
    if (i < 15) {
      cb::print(" ");
    } else {
      cb::print("\n");
    }
  }
  std::int32_t x = 17;
  if (x > 10) {
    if (cb::rem(x, 2) == 1) {
      x = cb::mul(x, 3);
    } else {
      x = cb::div(x, 2);
    }
  }
  cb::println(x);
  return 0;
}
