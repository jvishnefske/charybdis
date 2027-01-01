#include "charybdis.hpp"

// S1 methods: const methods (&self) and non-const methods (&mut self),
// declared in the struct and defined after it, using this->field,
// this->method() and (*this).

struct Vec2 {
  std::int32_t x;
  std::int32_t y;
  std::int64_t dot(const Vec2& o) const;
  std::int64_t norm2() const;
  Vec2 doubled() const;
  void add(const Vec2& o);
  void scale(std::int32_t k);
  void print() const;
};

struct Counter {
  std::uint32_t hits;
  std::uint32_t misses;
  void record(bool hit);
  std::uint32_t total() const;
  std::uint32_t percent() const;
};

std::int64_t Vec2::dot(const Vec2& o) const {
  const std::int64_t a = cb::mul(static_cast<std::int64_t>(this->x), static_cast<std::int64_t>(o.x));
  const std::int64_t b = cb::mul(static_cast<std::int64_t>(this->y), static_cast<std::int64_t>(o.y));
  return cb::add(a, b);
}

std::int64_t Vec2::norm2() const {
  return this->dot((*this));
}

Vec2 Vec2::doubled() const {
  Vec2 v = (*this);
  v.scale(2);
  return v;
}

void Vec2::add(const Vec2& o) {
  this->x = cb::add(this->x, o.x);
  this->y = cb::add(this->y, o.y);
}

void Vec2::scale(std::int32_t k) {
  this->x = cb::mul(this->x, k);
  this->y = cb::mul(this->y, k);
}

void Vec2::print() const {
  cb::print("(");
  cb::print(this->x);
  cb::print(", ");
  cb::print(this->y);
  cb::println(")");
}

void Counter::record(bool hit) {
  if (hit) {
    this->hits = cb::add(this->hits, 1U);
  } else {
    this->misses = cb::add(this->misses, 1U);
  }
}

std::uint32_t Counter::total() const {
  return cb::add(this->hits, this->misses);
}

std::uint32_t Counter::percent() const {
  const std::uint32_t t = this->total();
  return t == 0U ? 0U : cb::div(cb::mul(this->hits, 100U), t);
}

int main() {
  Vec2 a = Vec2{.x = 3, .y = 4};
  const Vec2 b = Vec2{.x = -1, .y = 2};
  cb::println(a.norm2());
  cb::println(a.dot(b));
  a.add(b);
  a.print();
  const Vec2 d = a.doubled();
  d.print();
  a.print();
  a.scale(-3);
  a.print();
  std::array<Vec2, 3> vs = std::array<Vec2, 3>{a, b, d};
  for (Vec2& v : vs) {
    v.add(b);
  }
  std::int64_t sum = 0L;
  for (const Vec2& v : vs) {
    sum = cb::add(sum, v.norm2());
  }
  cb::println(sum);
  Counter c = Counter{.hits = 0U, .misses = 0U};
  cb::println(c.percent());
  for (const std::uint32_t i : cb::range(0U, 20U)) {
    c.record(cb::rem(i, 3U) != 0U);
  }
  cb::println(c.total());
  cb::println(c.percent());
  return cb::narrow<std::int32_t>(c.hits);
}
