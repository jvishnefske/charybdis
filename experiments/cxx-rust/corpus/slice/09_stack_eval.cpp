#include "slice_rt.hpp"

struct Op {
  std::int32_t kind;
  std::int32_t val;
};

std::int32_t eval_ops(const std::vector<Op>& ops) {
  std::vector<std::int32_t> st = std::vector<std::int32_t>{};
  for (std::size_t i = 0; i < ops.size(); ++i) {
    const Op op = ops[i];
    if (op.kind == 0) {
      st.push_back(op.val);
    } else {
      const std::size_t n = st.size();
      const std::int32_t b = st[n - 1];
      st.pop_back();
      const std::int32_t a = st[n - 2];
      st.pop_back();
      if (op.kind == 1) {
        st.push_back(a + b);
      } else {
        st.push_back(a * b);
      }
    }
  }
  return st[0];
}

int main() {
  std::vector<Op> prog = std::vector<Op>{
    Op{.kind = 0, .val = 3},
    Op{.kind = 0, .val = 4},
    Op{.kind = 1, .val = 0},
    Op{.kind = 0, .val = 5},
    Op{.kind = 2, .val = 0}
  };
  slice_rt::println(eval_ops(prog));
  return 0;
}
