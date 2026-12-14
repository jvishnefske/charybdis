#include "charybdis.hpp"

// Vectors of structs and structs holding vectors: building, updating through
// an index and through `T&` loop variables, and deep copies (Clone).

struct Account {
  std::uint32_t id;
  std::int64_t balance;
};

struct Ledger {
  std::vector<Account> accounts;
  std::vector<std::int64_t> history;
};

void deposit(Ledger& l, std::size_t idx, std::int64_t amount);

std::int64_t net_worth(const Ledger& l);

void deposit(Ledger& l, std::size_t idx, std::int64_t amount) {
  l.accounts[idx].balance = cb::add(l.accounts[idx].balance, amount);
  l.history.push_back(amount);
}

std::int64_t net_worth(const Ledger& l) {
  std::int64_t t = 0L;
  for (const Account& a : l.accounts) {
    t = cb::add(t, a.balance);
  }
  return t;
}

int main() {
  Ledger l = Ledger{.accounts = std::vector<Account>{}, .history = std::vector<std::int64_t>{}};
  for (const std::uint32_t id : cb::range(100U, 104U)) {
    l.accounts.push_back(Account{.id = id, .balance = 0L});
  }
  deposit(l, 0UZ, 500L);
  deposit(l, 2UZ, -75L);
  deposit(l, 3UZ, 1000000000000L);
  cb::println(net_worth(l));
  cb::println(l.history.size());
  const Ledger before = l;
  for (Account& a : l.accounts) {
    a.balance = cb::mul(a.balance, 2L);
  }
  deposit(l, 1UZ, 1L);
  cb::println(net_worth(l));
  cb::println(net_worth(before));
  cb::println(l.history.size());
  cb::println(before.history.size());
  for (const Account& a : l.accounts) {
    cb::print(a.id);
    cb::print(":");
    cb::print(a.balance);
    cb::print(" ");
  }
  cb::println("");
  std::vector<Account> rich = std::vector<Account>{};
  for (const Account& a : l.accounts) {
    if (a.balance > 100L) {
      rich.push_back(a);
    }
  }
  cb::println(rich.size());
  rich[0].balance = 0L;
  cb::println(l.accounts[0].balance);
  cb::println(rich[0].id);
  return 0;
}
