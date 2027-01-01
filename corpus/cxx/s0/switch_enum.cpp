#include "charybdis.hpp"

// switch on an enum class, exhaustive without default; enum values as
// locals, struct fields and parameters; == on enums; casts to integers.

enum class Dir : std::int32_t { North = 0, East = 1, South = 2, West = 3 };

enum class Op : std::uint8_t { Add = 1, Sub = 2, Mul = 3, Halt = 9 };

struct Robot {
  std::int32_t x;
  std::int32_t y;
  Dir facing;
};

Dir turn_right(Dir d);

void step(Robot& r);

std::int64_t apply(Op op, std::int64_t a, std::int64_t b);

Dir turn_right(Dir d) {
  Dir out = Dir::North;
  switch (d) {
    case Dir::North: {
      out = Dir::East;
      break;
    }
    case Dir::East: {
      out = Dir::South;
      break;
    }
    case Dir::South: {
      out = Dir::West;
      break;
    }
    case Dir::West: {
      out = Dir::North;
      break;
    }
  }
  return out;
}

void step(Robot& r) {
  switch (r.facing) {
    case Dir::North: {
      r.y = cb::add(r.y, 1);
      break;
    }
    case Dir::South: {
      r.y = cb::sub(r.y, 1);
      break;
    }
    case Dir::East:
    case Dir::West: {
      const std::int32_t dx = r.facing == Dir::East ? 1 : -1;
      r.x = cb::add(r.x, dx);
      break;
    }
  }
}

std::int64_t apply(Op op, std::int64_t a, std::int64_t b) {
  std::int64_t r = a;
  switch (op) {
    case Op::Add: {
      r = cb::add(a, b);
      break;
    }
    case Op::Sub: {
      r = cb::sub(a, b);
      break;
    }
    case Op::Mul: {
      r = cb::mul(a, b);
      break;
    }
    case Op::Halt: {
      break;
    }
  }
  return r;
}

int main() {
  Robot r = Robot{.x = 0, .y = 0, .facing = Dir::North};
  const std::array<std::int32_t, 8> plan = std::array<std::int32_t, 8>{2, 1, 3, 1, 1, 4, 1, 2};
  for (const std::int32_t moves : plan) {
    for (const std::int32_t i : cb::range(0, moves)) {
      step(r);
      cb::print(i);
    }
    r.facing = turn_right(r.facing);
    cb::print(" ");
  }
  cb::println("");
  cb::print(r.x);
  cb::print(",");
  cb::print(r.y);
  cb::print(" facing ");
  cb::println(static_cast<std::int32_t>(r.facing));
  const std::array<Op, 5> ops = std::array<Op, 5>{Op::Add, Op::Mul, Op::Sub, Op::Halt, Op::Mul};
  std::int64_t acc = 1L;
  for (const Op op : ops) {
    acc = apply(op, acc, 6L);
    cb::print(static_cast<std::uint8_t>(op));
    cb::print("->");
    cb::print(acc);
    cb::print(" ");
  }
  cb::println("");
  cb::println(turn_right(Dir::West) == Dir::North);
  cb::println(turn_right(Dir::North) != Dir::East);
  return static_cast<std::int32_t>(r.facing);
}
