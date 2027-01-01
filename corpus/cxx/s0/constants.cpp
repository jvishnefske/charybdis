#include "charybdis.hpp"

// constexpr std::size_t constants as array sizes, loop bounds and values in
// expressions, in struct fields and parameter types.

constexpr std::size_t ROWS = 3UZ;

constexpr std::size_t COLS = 4UZ;

constexpr std::size_t CELLS = 12UZ;

struct Grid {
  std::array<std::array<std::int32_t, COLS>, ROWS> cells;
};

std::int32_t row_sum(const Grid& g, std::size_t r);

std::array<std::int32_t, CELLS> flatten(const Grid& g);

std::int32_t row_sum(const Grid& g, std::size_t r) {
  std::int32_t s = 0;
  for (const std::size_t c : cb::range(0UZ, COLS)) {
    s = cb::add(s, g.cells[r][c]);
  }
  return s;
}

std::array<std::int32_t, CELLS> flatten(const Grid& g) {
  std::array<std::int32_t, CELLS> out = cb::array_repeat<std::int32_t, CELLS>(0);
  for (const std::size_t r : cb::range(0UZ, ROWS)) {
    for (const std::size_t c : cb::range(0UZ, COLS)) {
      out[cb::add(cb::mul(r, COLS), c)] = g.cells[r][c];
    }
  }
  return out;
}

int main() {
  Grid g = Grid{.cells = cb::array_repeat<std::array<std::int32_t, COLS>, ROWS>(cb::array_repeat<std::int32_t, COLS>(0))};
  for (const std::size_t r : cb::range(0UZ, ROWS)) {
    for (const std::size_t c : cb::range(0UZ, COLS)) {
      g.cells[r][c] = cb::narrow<std::int32_t>(cb::add(cb::mul(r, 10UZ), c));
    }
  }
  for (const std::size_t r : cb::range(0UZ, ROWS)) {
    cb::println(row_sum(g, r));
  }
  const std::array<std::int32_t, CELLS> flat = flatten(g);
  for (const std::int32_t x : flat) {
    cb::print(x);
    cb::print(" ");
  }
  cb::println("");
  cb::println(flat.size() == cb::mul(ROWS, COLS));
  cb::println(CELLS);
  return 0;
}
