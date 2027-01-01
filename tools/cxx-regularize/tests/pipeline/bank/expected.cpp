#include "charybdis.hpp"

// Accounts with overloaded helpers, a default argument, an owned heap
// object and integer arithmetic on balances.
struct Account {
  std::int64_t balance;
  std::int32_t transactions;
};

std::int64_t fee_i64(std::int64_t amount) { return cb::div(amount, 100L); }
std::int32_t fee_i32(std::int32_t count) { return count > 5 ? 2 : 0; }

void deposit(Account &a, std::int64_t amount, bool charge) {
  a.balance = cb::sub(cb::add(a.balance, amount), charge ? fee_i64(amount) : 0);
  a.transactions = cb::add(a.transactions, 1);
}

bool withdraw(Account &a, std::int64_t amount) {
  if (amount > a.balance) {
    return false;
  }
  a.balance = cb::sub(a.balance, amount);
  a.transactions = cb::add(a.transactions, 1);
  return true;
}

int main() {
  Account *acct = new Account{0, 0};
  deposit(*acct, 10000, true);
  deposit(*acct, 2500, false);
  const bool ok = withdraw(*acct, 4000);
  const bool too_much = withdraw(*acct, 1000000);
  std::printf("%ld %d %d %d %d\n", acct->balance, acct->transactions, static_cast<std::int32_t>(ok), static_cast<std::int32_t>(too_much), fee_i32(acct->transactions));
  delete acct;
  return 0;
}
