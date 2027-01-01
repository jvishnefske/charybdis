#include "slice_rt.hpp"

// Single-file JSON micro-parser, arena AST builder, validator, and query engine.
// Written strictly in the Q2/Q3 C++17 vertical slice for Q6 throughput/memory
// benchmarking across Spike A (clang JSON AST) and Spike B (recursive descent).
//
// Token kinds:
//   0 = EOF, 1 = LBRACE, 2 = RBRACE, 3 = LBRACKET, 4 = RBRACKET,
//   5 = COLON, 6 = COMMA, 7 = STRING, 8 = NUMBER, 9 = TRUE,
//   10 = FALSE, 11 = NULL_TOK, 12 = ERROR
//
// Node kinds:
//   0 = NULL_NODE, 1 = BOOL_NODE, 2 = NUM_NODE, 3 = STR_NODE,
//   4 = ARRAY_NODE, 5 = OBJECT_NODE, 6 = PAIR_NODE

struct Token {
  std::int32_t kind;
  std::size_t start;
  std::size_t end;
  std::int64_t num_val;
  std::int32_t str_hash;
};

struct JsonNode {
  std::int32_t kind;
  std::int64_t num_val;
  std::int32_t bool_val;
  std::int32_t str_hash;
  std::size_t str_len;
  std::size_t first_child;
  std::size_t child_count;
  std::size_t next_sibling;
};

struct ParseState {
  std::size_t tok_pos;
  std::int32_t error_code;
  std::size_t depth;
};

struct TreeStats {
  std::size_t total_nodes;
  std::size_t max_depth;
  std::int64_t num_sum;
  std::int64_t hash_acc;
};

bool is_ws(std::int32_t ch) {
  return ch == 32 || ch == 9 || ch == 10 || ch == 13;
}

bool is_digit(std::int32_t ch) {
  return ch >= 48 && ch <= 57;
}

bool is_alpha(std::int32_t ch) {
  const bool lower = ch >= 97 && ch <= 122;
  const bool upper = ch >= 65 && ch <= 90;
  return lower || upper;
}

void push_ascii_word(std::vector<std::int32_t>& buf, const std::array<std::int32_t, 8>& chars, std::size_t len) {
  for (std::size_t i = 0; i < len; ++i) {
    buf.push_back(chars[i]);
  }
}

void push_quoted_key(std::vector<std::int32_t>& buf, const std::array<std::int32_t, 8>& chars, std::size_t len) {
  buf.push_back(34);
  for (std::size_t i = 0; i < len; ++i) {
    buf.push_back(chars[i]);
  }
  buf.push_back(34);
}

void push_int_digits(std::vector<std::int32_t>& buf, std::int64_t val) {
  std::int64_t v = val;
  if (v < 0) {
    buf.push_back(45);
    v = -v;
  }
  if (v == 0) {
    buf.push_back(48);
    return;
  }
  std::vector<std::int32_t> rev = std::vector<std::int32_t>{};
  while (v > 0) {
    const std::int64_t d = v % 10LL;
    rev.push_back(static_cast<std::int32_t>(48LL + d));
    v = v / 10LL;
  }
  std::size_t k = rev.size();
  while (k > 0) {
    k = k - 1;
    buf.push_back(rev[k]);
  }
}

std::int32_t match_keyword(const std::vector<std::int32_t>& src, std::size_t start, std::size_t end) {
  const std::size_t len = end - start;
  if (len == 4) {
    if (src[start] == 116 && src[start + 1] == 114 && src[start + 2] == 117 && src[start + 3] == 101) {
      return 9;
    }
    if (src[start] == 110 && src[start + 1] == 117 && src[start + 2] == 108 && src[start + 3] == 108) {
      return 11;
    }
  }
  if (len == 5) {
    if (src[start] == 102 && src[start + 1] == 97 && src[start + 2] == 108 && src[start + 3] == 115 && src[start + 4] == 101) {
      return 10;
    }
  }
  return 12;
}

std::int32_t hash_span(const std::vector<std::int32_t>& src, std::size_t start, std::size_t end) {
  std::int32_t h = 17;
  std::size_t i = start;
  while (i < end) {
    std::int32_t ch = src[i];
    if (ch == 92 && (i + 1) < end) {
      i = i + 1;
      ch = src[i];
    }
    h = ((h * 31) + ch) % 1000003;
    i = i + 1;
  }
  return h;
}

void tokenize(const std::vector<std::int32_t>& src, std::vector<Token>& out) {
  const std::size_t n = src.size();
  std::size_t i = 0;
  while (i < n) {
    const std::int32_t ch = src[i];
    if (is_ws(ch)) {
      i = i + 1;
    } else {
      if (ch == 123) {
        out.push_back(Token{.kind = 1, .start = i, .end = i + 1, .num_val = 0LL, .str_hash = 0});
        i = i + 1;
      } else {
        if (ch == 125) {
          out.push_back(Token{.kind = 2, .start = i, .end = i + 1, .num_val = 0LL, .str_hash = 0});
          i = i + 1;
        } else {
          if (ch == 91) {
            out.push_back(Token{.kind = 3, .start = i, .end = i + 1, .num_val = 0LL, .str_hash = 0});
            i = i + 1;
          } else {
            if (ch == 93) {
              out.push_back(Token{.kind = 4, .start = i, .end = i + 1, .num_val = 0LL, .str_hash = 0});
              i = i + 1;
            } else {
              if (ch == 58) {
                out.push_back(Token{.kind = 5, .start = i, .end = i + 1, .num_val = 0LL, .str_hash = 0});
                i = i + 1;
              } else {
                if (ch == 44) {
                  out.push_back(Token{.kind = 6, .start = i, .end = i + 1, .num_val = 0LL, .str_hash = 0});
                  i = i + 1;
                } else {
                  if (ch == 34) {
                    const std::size_t s_start = i + 1;
                    i = i + 1;
                    bool closed = false;
                    while (i < n && !closed) {
                      if (src[i] == 92 && (i + 1) < n) {
                        i = i + 2;
                      } else {
                        if (src[i] == 34) {
                          closed = true;
                        } else {
                          i = i + 1;
                        }
                      }
                    }
                    if (closed) {
                      const std::int32_t h = hash_span(src, s_start, i);
                      out.push_back(Token{.kind = 7, .start = s_start, .end = i, .num_val = 0LL, .str_hash = h});
                      i = i + 1;
                    } else {
                      out.push_back(Token{.kind = 12, .start = s_start, .end = i, .num_val = 0LL, .str_hash = 0});
                    }
                  } else {
                    if (ch == 45 || is_digit(ch)) {
                      const std::size_t n_start = i;
                      bool neg = false;
                      if (ch == 45) {
                        neg = true;
                        i = i + 1;
                      }
                      std::int64_t acc = 0LL;
                      std::size_t digits = 0;
                      while (i < n && is_digit(src[i])) {
                        acc = (acc * 10LL) + static_cast<std::int64_t>(src[i] - 48);
                        digits = digits + 1;
                        i = i + 1;
                      }
                      if (digits == 0) {
                        out.push_back(Token{.kind = 12, .start = n_start, .end = i, .num_val = 0LL, .str_hash = 0});
                      } else {
                        if (neg) {
                          acc = -acc;
                        }
                        out.push_back(Token{.kind = 8, .start = n_start, .end = i, .num_val = acc, .str_hash = 0});
                      }
                    } else {
                      if (is_alpha(ch)) {
                        const std::size_t k_start = i;
                        while (i < n && is_alpha(src[i])) {
                          i = i + 1;
                        }
                        const std::int32_t kw = match_keyword(src, k_start, i);
                        out.push_back(Token{.kind = kw, .start = k_start, .end = i, .num_val = 0LL, .str_hash = 0});
                      } else {
                        out.push_back(Token{.kind = 12, .start = i, .end = i + 1, .num_val = 0LL, .str_hash = 0});
                        i = i + 1;
                      }
                    }
                  }
                }
              }
            }
          }
        }
      }
    }
  }
  out.push_back(Token{.kind = 0, .start = n, .end = n, .num_val = 0LL, .str_hash = 0});
}

std::size_t alloc_node(std::vector<JsonNode>& arena, JsonNode node) {
  const std::size_t idx = arena.size();
  arena.push_back(node);
  return idx;
}

std::size_t parse_value(const std::vector<Token>& toks, ParseState& st, std::vector<JsonNode>& arena);

std::size_t parse_array(const std::vector<Token>& toks, ParseState& st, std::vector<JsonNode>& arena) {
  st.tok_pos = st.tok_pos + 1;
  const std::size_t arr_idx = alloc_node(
    arena,
    JsonNode{
      .kind = 4,
      .num_val = 0LL,
      .bool_val = 0,
      .str_hash = 0,
      .str_len = 0,
      .first_child = 0,
      .child_count = 0,
      .next_sibling = 0
    }
  );
  if (toks[st.tok_pos].kind == 4) {
    st.tok_pos = st.tok_pos + 1;
    return arr_idx;
  }
  std::size_t first = 0;
  std::size_t prev = 0;
  std::size_t count = 0;
  bool done = false;
  while (!done && st.error_code == 0) {
    const std::size_t elem = parse_value(toks, st, arena);
    if (st.error_code != 0) {
      return arr_idx;
    }
    if (count == 0) {
      first = elem;
    } else {
      arena[prev].next_sibling = elem;
    }
    prev = elem;
    count = count + 1;
    if (toks[st.tok_pos].kind == 6) {
      st.tok_pos = st.tok_pos + 1;
    } else {
      if (toks[st.tok_pos].kind == 4) {
        st.tok_pos = st.tok_pos + 1;
        done = true;
      } else {
        st.error_code = 2;
      }
    }
  }
  arena[arr_idx].first_child = first;
  arena[arr_idx].child_count = count;
  return arr_idx;
}

std::size_t parse_object(const std::vector<Token>& toks, ParseState& st, std::vector<JsonNode>& arena) {
  st.tok_pos = st.tok_pos + 1;
  const std::size_t obj_idx = alloc_node(
    arena,
    JsonNode{
      .kind = 5,
      .num_val = 0LL,
      .bool_val = 0,
      .str_hash = 0,
      .str_len = 0,
      .first_child = 0,
      .child_count = 0,
      .next_sibling = 0
    }
  );
  if (toks[st.tok_pos].kind == 2) {
    st.tok_pos = st.tok_pos + 1;
    return obj_idx;
  }
  std::size_t first = 0;
  std::size_t prev = 0;
  std::size_t count = 0;
  bool done = false;
  while (!done && st.error_code == 0) {
    if (toks[st.tok_pos].kind != 7) {
      st.error_code = 3;
      return obj_idx;
    }
    const Token key_tok = toks[st.tok_pos];
    st.tok_pos = st.tok_pos + 1;
    if (toks[st.tok_pos].kind != 5) {
      st.error_code = 4;
      return obj_idx;
    }
    st.tok_pos = st.tok_pos + 1;
    const std::size_t val_idx = parse_value(toks, st, arena);
    if (st.error_code != 0) {
      return obj_idx;
    }
    const std::size_t pair_idx = alloc_node(
      arena,
      JsonNode{
        .kind = 6,
        .num_val = 0LL,
        .bool_val = 0,
        .str_hash = key_tok.str_hash,
        .str_len = key_tok.end - key_tok.start,
        .first_child = val_idx,
        .child_count = 1,
        .next_sibling = 0
      }
    );
    if (count == 0) {
      first = pair_idx;
    } else {
      arena[prev].next_sibling = pair_idx;
    }
    prev = pair_idx;
    count = count + 1;
    if (toks[st.tok_pos].kind == 6) {
      st.tok_pos = st.tok_pos + 1;
    } else {
      if (toks[st.tok_pos].kind == 2) {
        st.tok_pos = st.tok_pos + 1;
        done = true;
      } else {
        st.error_code = 5;
      }
    }
  }
  arena[obj_idx].first_child = first;
  arena[obj_idx].child_count = count;
  return obj_idx;
}

std::size_t parse_value(const std::vector<Token>& toks, ParseState& st, std::vector<JsonNode>& arena) {
  if (st.depth > 32) {
    st.error_code = 9;
    return 0;
  }
  st.depth = st.depth + 1;
  const Token tok = toks[st.tok_pos];
  std::size_t res = 0;
  if (tok.kind == 11) {
    st.tok_pos = st.tok_pos + 1;
    res = alloc_node(
      arena,
      JsonNode{.kind = 0, .num_val = 0LL, .bool_val = 0, .str_hash = 0, .str_len = 0, .first_child = 0, .child_count = 0, .next_sibling = 0}
    );
  } else {
    if (tok.kind == 9 || tok.kind == 10) {
      st.tok_pos = st.tok_pos + 1;
      std::int32_t bv = 0;
      if (tok.kind == 9) {
        bv = 1;
      }
      res = alloc_node(
        arena,
        JsonNode{.kind = 1, .num_val = 0LL, .bool_val = bv, .str_hash = 0, .str_len = 0, .first_child = 0, .child_count = 0, .next_sibling = 0}
      );
    } else {
      if (tok.kind == 8) {
        st.tok_pos = st.tok_pos + 1;
        res = alloc_node(
          arena,
          JsonNode{.kind = 2, .num_val = tok.num_val, .bool_val = 0, .str_hash = 0, .str_len = 0, .first_child = 0, .child_count = 0, .next_sibling = 0}
        );
      } else {
        if (tok.kind == 7) {
          st.tok_pos = st.tok_pos + 1;
          res = alloc_node(
            arena,
            JsonNode{.kind = 3, .num_val = 0LL, .bool_val = 0, .str_hash = tok.str_hash, .str_len = tok.end - tok.start, .first_child = 0, .child_count = 0, .next_sibling = 0}
          );
        } else {
          if (tok.kind == 3) {
            res = parse_array(toks, st, arena);
          } else {
            if (tok.kind == 1) {
              res = parse_object(toks, st, arena);
            } else {
              st.error_code = 1;
            }
          }
        }
      }
    }
  }
  st.depth = st.depth - 1;
  return res;
}

void walk_tree(const std::vector<JsonNode>& arena, std::size_t idx, std::size_t depth, TreeStats& stats) {
  const JsonNode n = arena[idx];
  stats.total_nodes = stats.total_nodes + 1;
  if (depth > stats.max_depth) {
    stats.max_depth = depth;
  }
  if (n.kind == 2) {
    stats.num_sum = stats.num_sum + n.num_val;
  }
  const std::int64_t contrib = (static_cast<std::int64_t>(n.kind) * 131LL)
    + (n.num_val * 7LL)
    + (static_cast<std::int64_t>(n.bool_val) * 19LL)
    + static_cast<std::int64_t>(n.str_hash)
    + static_cast<std::int64_t>(n.str_len * 3);
  stats.hash_acc = ((stats.hash_acc * 37LL) + contrib) % 1000000007LL;

  if (n.kind == 4 || n.kind == 5) {
    std::size_t cur = n.first_child;
    for (std::size_t c = 0; c < n.child_count; ++c) {
      walk_tree(arena, cur, depth + 1, stats);
      cur = arena[cur].next_sibling;
    }
  } else {
    if (n.kind == 6) {
      walk_tree(arena, n.first_child, depth + 1, stats);
    }
  }
}

std::int64_t parse_and_checksum(const std::vector<std::int32_t>& src) {
  std::vector<Token> toks = std::vector<Token>{};
  tokenize(src, toks);
  std::vector<JsonNode> arena = std::vector<JsonNode>{};
  ParseState st = ParseState{.tok_pos = 0, .error_code = 0, .depth = 0};
  const std::size_t root = parse_value(toks, st, arena);
  if (st.error_code != 0) {
    return static_cast<std::int64_t>(-st.error_code);
  }
  if (toks[st.tok_pos].kind != 0) {
    return -99LL;
  }
  TreeStats stats = TreeStats{.total_nodes = 0, .max_depth = 0, .num_sum = 0LL, .hash_acc = 0LL};
  walk_tree(arena, root, 1, stats);
  return (stats.hash_acc + stats.num_sum + static_cast<std::int64_t>(stats.total_nodes * 100 + stats.max_depth)) % 1000000007LL;
}

std::vector<std::int32_t> build_doc_records(std::size_t count) {
  std::vector<std::int32_t> buf = std::vector<std::int32_t>{};
  const std::array<std::int32_t, 8> k_items = std::array<std::int32_t, 8>{105, 116, 101, 109, 115, 0, 0, 0};
  const std::array<std::int32_t, 8> k_id = std::array<std::int32_t, 8>{105, 100, 0, 0, 0, 0, 0, 0};
  const std::array<std::int32_t, 8> k_val = std::array<std::int32_t, 8>{118, 97, 108, 0, 0, 0, 0, 0};
  const std::array<std::int32_t, 8> k_ok = std::array<std::int32_t, 8>{111, 107, 0, 0, 0, 0, 0, 0};
  const std::array<std::int32_t, 8> k_meta = std::array<std::int32_t, 8>{109, 101, 116, 97, 0, 0, 0, 0};
  const std::array<std::int32_t, 8> w_true = std::array<std::int32_t, 8>{116, 114, 117, 101, 0, 0, 0, 0};
  const std::array<std::int32_t, 8> w_false = std::array<std::int32_t, 8>{102, 97, 108, 115, 101, 0, 0, 0};
  const std::array<std::int32_t, 8> w_null = std::array<std::int32_t, 8>{110, 117, 108, 108, 0, 0, 0, 0};

  buf.push_back(123);
  push_quoted_key(buf, k_items, 5);
  buf.push_back(58);
  buf.push_back(91);
  for (std::size_t i = 0; i < count; ++i) {
    if (i > 0) {
      buf.push_back(44);
    }
    buf.push_back(123);
    push_quoted_key(buf, k_id, 2);
    buf.push_back(58);
    push_int_digits(buf, static_cast<std::int64_t>(i + 1));
    buf.push_back(44);
    push_quoted_key(buf, k_val, 3);
    buf.push_back(58);
    const std::int64_t signed_v = static_cast<std::int64_t>((i * 17) + 3) - 40LL;
    push_int_digits(buf, signed_v);
    buf.push_back(44);
    push_quoted_key(buf, k_ok, 2);
    buf.push_back(58);
    if ((i % 2) == 0) {
      push_ascii_word(buf, w_true, 4);
    } else {
      push_ascii_word(buf, w_false, 5);
    }
    buf.push_back(44);
    push_quoted_key(buf, k_meta, 4);
    buf.push_back(58);
    if ((i % 3) == 0) {
      push_ascii_word(buf, w_null, 4);
    } else {
      buf.push_back(91);
      push_int_digits(buf, static_cast<std::int64_t>(i));
      buf.push_back(44);
      push_int_digits(buf, static_cast<std::int64_t>(i * i));
      buf.push_back(93);
    }
    buf.push_back(125);
  }
  buf.push_back(93);
  buf.push_back(125);
  return buf;
}

std::vector<std::int32_t> build_nested_arrays(std::size_t depth) {
  std::vector<std::int32_t> buf = std::vector<std::int32_t>{};
  for (std::size_t i = 0; i < depth; ++i) {
    buf.push_back(91);
    push_int_digits(buf, static_cast<std::int64_t>(i + 1));
    buf.push_back(44);
  }
  push_int_digits(buf, 999LL);
  for (std::size_t i = 0; i < depth; ++i) {
    buf.push_back(93);
  }
  return buf;
}

std::vector<std::int32_t> build_invalid_doc() {
  std::vector<std::int32_t> buf = std::vector<std::int32_t>{};
  buf.push_back(123);
  buf.push_back(34);
  buf.push_back(97);
  buf.push_back(34);
  buf.push_back(44);
  buf.push_back(49);
  buf.push_back(125);
  return buf;
}

int main() {
  const std::vector<std::int32_t> doc1 = build_doc_records(12);
  const std::vector<std::int32_t> doc2 = build_doc_records(25);
  const std::vector<std::int32_t> doc3 = build_nested_arrays(10);
  const std::vector<std::int32_t> doc4 = build_invalid_doc();

  const std::int64_t c1 = parse_and_checksum(doc1);
  const std::int64_t c2 = parse_and_checksum(doc2);
  const std::int64_t c3 = parse_and_checksum(doc3);
  const std::int64_t c4 = parse_and_checksum(doc4);

  const std::int64_t total = (c1 + c2 + c3 + c4) % 1000000007LL;
  slice_rt::println(total);
  return 0;
}
