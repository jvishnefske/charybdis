#include <cstdio>

// Accounts with overloaded helpers, a default argument, an owned heap
// object and integer arithmetic on balances.
struct Account {
  long balance;
  int transactions;
};

long fee(long amount) { return amount / 100; }
int fee(int count) { return count > 5 ? 2 : 0; }

void deposit(Account &a, long amount, bool charge = true) {
  a.balance = a.balance + amount - (charge ? fee(amount) : 0);
  a.transactions = a.transactions + 1;
}

bool withdraw(Account &a, long amount) {
  if (amount > a.balance) {
    return false;
  }
  a.balance -= amount;
  a.transactions++;
  return true;
}

int main() {
  Account *acct = new Account{0, 0};
  deposit(*acct, 10000);
  deposit(*acct, 2500, false);
  bool ok = withdraw(*acct, 4000);
  bool too_much = withdraw(*acct, 1000000);
  std::printf("%ld %d %d %d %d\n", acct->balance, acct->transactions, ok, too_much, fee(acct->transactions));
  delete acct;
  return 0;
}
