// In the style of the classic tiny stack-machine interpreter (opcode switch dispatch loop). Own code.
#include "charybdis.hpp"

constexpr std::size_t CODE = 22UZ;

constexpr std::size_t REGS = 4UZ;

enum class Op : std::int32_t { Push = 0, Load = 1, Store = 2, Add = 3, Sub = 4, Mul = 5, Jz = 6, Jmp = 7, Print = 8, Halt = 9 };

struct Instr {
  Op op;
  std::int64_t arg;
};

std::int64_t pop(std::vector<std::int64_t>& stack);

std::uint32_t run(std::span<const Instr> code);

std::int64_t pop(std::vector<std::int64_t>& stack) {
  const std::size_t n = stack.size();
  if (n == 0UZ) {
    cb::abort();
  }
  const std::int64_t v = stack[cb::sub(n, 1UZ)];
  stack.pop_back();
  return v;
}

std::uint32_t run(std::span<const Instr> code) {
  std::vector<std::int64_t> stack = std::vector<std::int64_t>{};
  std::array<std::int64_t, REGS> regs = cb::array_repeat<std::int64_t, REGS>(0L);
  std::size_t pc = 0UZ;
  std::uint32_t executed = 0U;
  bool running = true;
  while (running) {
    const Instr ins = code[pc];
    pc = cb::add(pc, 1UZ);
    executed = cb::add(executed, 1U);
    switch (ins.op) {
      case Op::Push: {
        stack.push_back(ins.arg);
        break;
      }
      case Op::Load: {
        stack.push_back(regs[cb::narrow<std::size_t>(ins.arg)]);
        break;
      }
      case Op::Store: {
        const std::int64_t v = pop(stack);
        regs[cb::narrow<std::size_t>(ins.arg)] = v;
        break;
      }
      case Op::Add:
      case Op::Sub:
      case Op::Mul: {
        const std::int64_t b = pop(stack);
        const std::int64_t a = pop(stack);
        std::int64_t r = 0L;
        if (ins.op == Op::Add) {
          r = cb::add(a, b);
        } else if (ins.op == Op::Sub) {
          r = cb::sub(a, b);
        } else {
          r = cb::mul(a, b);
        }
        stack.push_back(r);
        break;
      }
      case Op::Jz: {
        const std::int64_t v = pop(stack);
        if (v == 0L) {
          pc = cb::narrow<std::size_t>(ins.arg);
        }
        break;
      }
      case Op::Jmp: {
        pc = cb::narrow<std::size_t>(ins.arg);
        break;
      }
      case Op::Print: {
        const std::int64_t v = pop(stack);
        cb::println(v);
        break;
      }
      case Op::Halt: {
        running = false;
        break;
      }
    }
  }
  return executed;
}

int main() {
  const std::array<Instr, CODE> factorial = std::array<Instr, CODE>{Instr{.op = Op::Push, .arg = 12L}, Instr{.op = Op::Store, .arg = 0L}, Instr{.op = Op::Push, .arg = 1L}, Instr{.op = Op::Store, .arg = 1L}, Instr{.op = Op::Load, .arg = 0L}, Instr{.op = Op::Jz, .arg = 15L}, Instr{.op = Op::Load, .arg = 1L}, Instr{.op = Op::Load, .arg = 0L}, Instr{.op = Op::Mul, .arg = 0L}, Instr{.op = Op::Store, .arg = 1L}, Instr{.op = Op::Load, .arg = 0L}, Instr{.op = Op::Push, .arg = 1L}, Instr{.op = Op::Sub, .arg = 0L}, Instr{.op = Op::Store, .arg = 0L}, Instr{.op = Op::Jmp, .arg = 4L}, Instr{.op = Op::Load, .arg = 1L}, Instr{.op = Op::Print, .arg = 0L}, Instr{.op = Op::Push, .arg = 7L}, Instr{.op = Op::Push, .arg = 5L}, Instr{.op = Op::Add, .arg = 0L}, Instr{.op = Op::Print, .arg = 0L}, Instr{.op = Op::Halt, .arg = 0L}};
  const std::uint32_t steps = run(factorial);
  cb::print("steps: ");
  cb::println(steps);
  cb::print("opcode of Print: ");
  cb::println(static_cast<std::int32_t>(Op::Print));
  return cb::narrow<std::int32_t>(cb::rem(steps, 100U));
}
