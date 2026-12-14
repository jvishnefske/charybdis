// In the style of the classic Conway's Game of Life step on a small toroidal grid. Own code.
#include "charybdis.hpp"

constexpr std::size_t W = 8UZ;

constexpr std::size_t H = 6UZ;

std::uint8_t neighbours(const std::array<std::array<std::uint8_t, W>, H>& g, std::size_t r, std::size_t c);

std::array<std::array<std::uint8_t, W>, H> step(const std::array<std::array<std::uint8_t, W>, H>& g);

std::uint32_t show(const std::array<std::array<std::uint8_t, W>, H>& g);

std::uint8_t neighbours(const std::array<std::array<std::uint8_t, W>, H>& g, std::size_t r, std::size_t c) {
  std::uint8_t n = std::uint8_t{0};
  for (const std::size_t dr : cb::range(0UZ, 3UZ)) {
    for (const std::size_t dc : cb::range(0UZ, 3UZ)) {
      if (dr != 1UZ || dc != 1UZ) {
        const std::size_t rr = cb::rem(cb::sub(cb::add(cb::add(r, H), dr), 1UZ), H);
        const std::size_t cc = cb::rem(cb::sub(cb::add(cb::add(c, W), dc), 1UZ), W);
        n = cb::add(n, g[rr][cc]);
      }
    }
  }
  return n;
}

std::array<std::array<std::uint8_t, W>, H> step(const std::array<std::array<std::uint8_t, W>, H>& g) {
  std::array<std::array<std::uint8_t, W>, H> next = cb::array_repeat<std::array<std::uint8_t, W>, H>(cb::array_repeat<std::uint8_t, W>(std::uint8_t{0}));
  for (const std::size_t r : cb::range(0UZ, H)) {
    for (const std::size_t c : cb::range(0UZ, W)) {
      const std::uint8_t n = neighbours(g, r, c);
      const bool born = n == std::uint8_t{3};
      const bool survives = g[r][c] == std::uint8_t{1} && n == std::uint8_t{2};
      if (born || survives) {
        next[r][c] = std::uint8_t{1};
      }
    }
  }
  return next;
}

std::uint32_t show(const std::array<std::array<std::uint8_t, W>, H>& g) {
  std::uint32_t live = 0U;
  for (const std::array<std::uint8_t, W>& row : g) {
    for (const std::uint8_t cell : row) {
      if (cell == std::uint8_t{1}) {
        cb::print("#");
        live = cb::add(live, 1U);
      } else {
        cb::print(".");
      }
    }
    cb::println("");
  }
  return live;
}

int main() {
  std::array<std::array<std::uint8_t, W>, H> g = cb::array_repeat<std::array<std::uint8_t, W>, H>(cb::array_repeat<std::uint8_t, W>(std::uint8_t{0}));
  g[0UZ][1UZ] = std::uint8_t{1};
  g[1UZ][2UZ] = std::uint8_t{1};
  g[2UZ][0UZ] = std::uint8_t{1};
  g[2UZ][1UZ] = std::uint8_t{1};
  g[2UZ][2UZ] = std::uint8_t{1};
  g[4UZ][5UZ] = std::uint8_t{1};
  g[4UZ][6UZ] = std::uint8_t{1};
  g[4UZ][7UZ] = std::uint8_t{1};
  std::uint32_t live = 0U;
  for (const std::uint32_t round : cb::range(0U, 5U)) {
    cb::print("generation ");
    cb::println(round);
    live = show(g);
    g = step(g);
  }
  cb::print("live cells: ");
  cb::println(live);
  return cb::narrow<std::int32_t>(live);
}
