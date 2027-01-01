#include <cstdint>
#include <cstdio>

class Vault {
  std::int32_t code_;
 public:
  explicit Vault(std::int32_t c) : code_(c) {}
  friend std::int32_t audit(const Vault& v);
};

std::int32_t audit(const Vault& v) { return v.code_ * 3; }

int main() {
  Vault v(17);
  std::printf("checksum=%d\n", audit(v));
  return 0;
}
