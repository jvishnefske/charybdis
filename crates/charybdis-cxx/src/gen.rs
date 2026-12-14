//! A seeded generator of random S0 programs (docs/bijection.md §2, laws
//! L1c and L2), and the bodies of the property tests that use them.
//!
//! [`program`] turns a seed into a well-typed core [`Program`] inside the
//! subset: a few constants, enums and structs, a few functions taking
//! parameters by value, by shared and mutable reference and as slices, and
//! a `main` that calls them, prints what it computes and returns an exit
//! code in `0..=100`. The same seed always gives the same program; the
//! pseudo-random numbers come from a splitmix64 generator ([`Rng`]), so the
//! sequence does not depend on any library version.
//!
//! # What the programs respect
//!
//! - Typing: operands of a binary operator have the same type (shift
//!   amounts included); casts go between integer types, or from `bool` or
//!   an enum to an integer; a `match` on an integer has a default, a
//!   `match` on an enum either covers every variant or has one.
//! - §6.3 aliasing: the root variable of a `&mut` argument is mentioned by
//!   no other argument of the same call (the roots are chosen first and
//!   hidden while the other arguments are generated), and a mutable place
//!   never mentions its own root in an index.
//! - §6.4 evaluation order: a call of a program function, a print, an
//!   abort or a mutating method is always a whole statement, a whole `let`
//!   initialiser or the whole right side of an assignment, so it is never
//!   an operand next to something that can abort or have an effect. When
//!   an expression needs the value of a call, the call is bound to a fresh
//!   local by a `let` just before the statement.
//! - Views (`&T`, `&mut T`, slices) are only parameters and loop variables.
//! - Termination: no recursion (a function calls only functions defined
//!   before it), `while` and `loop` run a counter that the body cannot
//!   touch and that is incremented first thing (so `continue` cannot skip
//!   it), ranges have literal bounds a few apart or end at a container's
//!   length, and a container is never mutated while it is iterated (its
//!   root is hidden in the loop body).
//! - Control flow: every function that returns a value ends with
//!   `return`; `break`, `continue` and `return` are only ever the last
//!   statement of their block; `break` and `continue` never appear inside a
//!   `match` arm unless a loop inside that arm encloses them.
//! - Integer hazards come at a controlled rate. Ordinary arithmetic keeps
//!   its operands small with masks (`(a & 15) + (b & 15)`, `a / ((b & 7) |
//!   1)`, `a << (b & 31)`, `T::try_from(a & 63)`), so it cannot overflow
//!   whatever the variables hold, while literals and the operands of the
//!   operations that cannot fail (`as`, bit operations, `wrapping_*`)
//!   include every edge value. A fraction of programs ([`Config`]) is
//!   *risky*: in those, some operations take raw operands, some indices
//!   are out of range, some options are unwrapped unguarded, and some
//!   branches call `cb::abort()`. Most programs run to completion and some
//!   abort.
//!
//! # Conventions of the tree
//!
//! These are the choices the generator makes where the core leaves room;
//! the importers must produce the same tree for the printed program.
//!
//! - An argument bound to a `&T` / `&mut T` / slice parameter is
//!   `Borrow { e }` of an owned place (or, for `&T`, of any value), or the
//!   variable itself when it already has exactly the parameter's type.
//! - A print of an integer or `bool` is `Builtin { Print | Println,
//!   [Borrow { mutable: false, e }] }`, or `[Var(r)]` for a reference
//!   variable `r`; a print of a string literal is `[Str(..)]`.
//! - A reference variable read as a whole value is `Deref(Var(r))`; its
//!   fields are `Field { e: Var(r), .. }` (no `Deref`), and a slice is
//!   indexed as `Index { e: Var(s), .. }`.
//! - `None_` carries the option type itself, `Ty::Option(inner)`.
//! - `Str` holds the string's value (escapes decoded).
//! - Integer literals are never the operand of a cast, of a negation, or
//!   the receiver of a method (Rust would type an unsuffixed literal from
//!   the context there, or not at all).

use crate::core::{
    Arm, BinOp, Block, Builtin, CastKind, Const, Expr, ExprKind, Field, ForEachKind, Function, Int,
    Len, Method, Param, Pat, Pos, Program, Stmt, StmtKind, Ty, TypeDef, UnOp,
};

/// A splitmix64 pseudo-random number generator: tiny, fast, and fixed
/// forever, so a seed names the same program in every build.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    /// A generator started from `seed`.
    pub fn new(seed: u64) -> Self {
        Rng { state: seed }
    }

    /// The next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in `0..n` (0 when `n` is 0).
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next_u64() % n
        }
    }

    /// A number in `lo..=hi`.
    pub fn range(&mut self, lo: i128, hi: i128) -> i128 {
        if hi <= lo {
            return lo;
        }
        let span = (hi - lo) as u128 + 1;
        let r = ((self.next_u64() as u128) << 64 | self.next_u64() as u128) % span;
        lo + r as i128
    }

    /// True with probability `per_mille / 1000`.
    pub fn chance(&mut self, per_mille: u32) -> bool {
        self.below(1000) < u64::from(per_mille)
    }

    /// An index chosen with the given weights (at least one must be
    /// positive).
    pub fn weighted(&mut self, weights: &[u32]) -> usize {
        let total: u64 = weights.iter().map(|&w| u64::from(w)).sum();
        let mut r = self.below(total);
        for (i, &w) in weights.iter().enumerate() {
            if r < u64::from(w) {
                return i;
            }
            r -= u64::from(w);
        }
        weights.len() - 1
    }

    /// One element of a non-empty slice.
    pub fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.below(xs.len() as u64) as usize]
    }
}

/// The knobs of the generator. [`Config::default`] is what the property
/// tests use.
#[derive(Clone, Debug)]
pub struct Config {
    /// At most this many enums and this many structs.
    pub max_types: usize,
    /// At most this many functions besides `main`.
    pub max_fns: usize,
    /// At most this many parameters per function.
    pub max_params: usize,
    /// At most this many statements per block (before the `let`s that bind
    /// call results and the prints that show values).
    pub max_stmts: usize,
    /// At most this many statements in `main`'s body between the calls.
    pub max_main_stmts: usize,
    /// Blocks nest at most this deep inside a function body.
    pub max_block_depth: u32,
    /// Expressions nest at most this deep.
    pub max_expr_depth: u32,
    /// The fraction of programs, in thousandths, that are risky.
    pub risky_per_mille: u32,
    /// In a risky program, the chance in thousandths that a fallible
    /// operation takes unconstrained operands (or an index is out of
    /// range, an option is unwrapped unguarded, a branch aborts).
    pub risky_danger: u32,
    /// The same chance in the other programs.
    pub calm_danger: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            max_types: 2,
            max_fns: 4,
            max_params: 3,
            max_stmts: 5,
            max_main_stmts: 6,
            max_block_depth: 3,
            max_expr_depth: 3,
            risky_per_mille: 250,
            risky_danger: 60,
            calm_danger: 0,
        }
    }
}

/// A random program from the S0 grammar, determined by `seed`, with the
/// default [`Config`].
pub fn program(seed: u64) -> Program {
    program_with(seed, &Config::default())
}

/// A random program from the S0 grammar, determined by `seed` and `cfg`.
pub fn program_with(seed: u64, cfg: &Config) -> Program {
    let mut rng = Rng::new(seed);
    let danger = if rng.chance(cfg.risky_per_mille) {
        cfg.risky_danger
    } else {
        cfg.calm_danger
    };
    let mut g = Gen {
        rng,
        cfg: cfg.clone(),
        danger,
        prog: Program::default(),
        sigs: Vec::new(),
        next_name: 0,
        scopes: Vec::new(),
        hidden: Vec::new(),
        pre: Vec::new(),
        loops: 0,
        in_match: false,
        ret: Ty::Unit,
        is_main: false,
        callable: 0,
        inferred: Vec::new(),
    };
    g.consts();
    g.types();
    g.functions();
    crate::core::normalize(&mut g.prog);
    g.prog
}

// ---------------------------------------------------------------------------
// Expression builders.

fn mk(kind: ExprKind) -> Expr {
    Expr::new(kind)
}

fn st(kind: StmtKind) -> Stmt {
    Stmt::new(kind)
}

fn lit(t: Int, value: i128) -> Expr {
    debug_assert!(t.contains(value));
    mk(ExprKind::Int { value, ty: t })
}

fn var(n: &str) -> Expr {
    mk(ExprKind::Var(n.to_string()))
}

fn bin(op: BinOp, l: Expr, r: Expr) -> Expr {
    mk(ExprKind::Binary {
        op,
        l: Box::new(l),
        r: Box::new(r),
    })
}

fn un(op: UnOp, e: Expr) -> Expr {
    mk(ExprKind::Unary { op, e: Box::new(e) })
}

fn cast(kind: CastKind, ty: Int, e: Expr) -> Expr {
    mk(ExprKind::Cast {
        kind,
        ty,
        e: Box::new(e),
    })
}

fn method(recv: Expr, m: Method, args: Vec<Expr>) -> Expr {
    mk(ExprKind::Method {
        recv: Box::new(recv),
        m,
        args,
    })
}

fn borrow(mutable: bool, e: Expr) -> Expr {
    mk(ExprKind::Borrow {
        mutable,
        e: Box::new(e),
    })
}

fn builtin(f: Builtin, args: Vec<Expr>) -> Expr {
    mk(ExprKind::Builtin { f, args })
}

fn is_lit(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Int { .. })
}

/// The variable at the root of a place, if `e` is one.
fn root_of(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Var(n) => Some(n),
        ExprKind::Field { e, .. } | ExprKind::Index { e, .. } | ExprKind::Deref(e) => root_of(e),
        ExprKind::Borrow { e, .. } => root_of(e),
        _ => None,
    }
}

/// A print of a value: the reference itself for a reference variable read
/// through `*r`, `&e` otherwise.
/// An argument bound to a reference parameter: a reference variable read
/// whole (`Deref(r)`) is passed as itself (a `&mut` coerces to `&`), any
/// other value is borrowed.
fn pass_ref(mutable: bool, e: Expr) -> Expr {
    match e.kind {
        ExprKind::Deref(inner) if matches!(inner.kind, ExprKind::Var(_)) => *inner,
        kind => borrow(mutable, Expr::new(kind)),
    }
}

fn print_arg(e: Expr) -> Expr {
    match e.kind {
        ExprKind::Deref(inner) if matches!(inner.kind, ExprKind::Var(_)) => *inner,
        _ => borrow(false, e),
    }
}

// ---------------------------------------------------------------------------
// The generator.

/// What the generator knows about a variable in scope.
#[derive(Clone, Debug)]
struct Var {
    name: String,
    ty: Ty,
    /// The program may assign it (or borrow it `&mut`): locals and
    /// by-value parameters, not loop variables, counters or constants.
    assignable: bool,
    /// For a vector or a slice: a lower bound on its length.
    min_len: u64,
    /// For a `usize` loop variable: what it is known to be below.
    bound: Option<IdxBound>,
}

#[derive(Clone, Debug)]
enum IdxBound {
    /// Below a literal.
    Below(u64),
    /// Below the length of this container expression.
    LenOf(Expr),
}

/// A function's signature, known before any body is generated.
#[derive(Clone, Debug)]
struct Sig {
    name: String,
    /// Parameters, each with the minimum length a slice argument must have.
    params: Vec<(Param, u64)>,
    ret: Ty,
}

/// One step of a path from a variable.
#[derive(Clone, Debug)]
enum Step {
    Field(String),
    /// An index into a container known to hold at least this many
    /// elements.
    Index(u64),
}

/// A place or value reachable from a variable: `root.f[i].g`.
#[derive(Clone, Debug)]
struct Path {
    root: String,
    /// The root is a reference (`&T`, `&mut T`): read as a whole, it is
    /// `*root`.
    root_is_ref: bool,
    steps: Vec<Step>,
    ty: Ty,
}

struct Gen {
    rng: Rng,
    cfg: Config,
    /// This program's chance, in thousandths, of a risky operation.
    danger: u32,
    prog: Program,
    sigs: Vec<Sig>,
    next_name: u32,
    scopes: Vec<Vec<Var>>,
    /// Variables that may not be mentioned right now: the container of the
    /// enclosing `for`, the `&mut` roots of the call being built.
    hidden: Vec<String>,
    /// `let`s to emit before the statement being generated.
    pre: Vec<Stmt>,
    loops: u32,
    /// Inside a `match` arm, with no loop between it and here.
    in_match: bool,
    ret: Ty,
    is_main: bool,
    /// The functions the current body may call: `sigs[..callable]`.
    callable: usize,
    /// `i32` loop variables of ranges with literal bounds: Rust infers
    /// their type (see [`Gen::anchored`]).
    inferred: Vec<String>,
}

const ALL_INTS: [Int; 9] = Int::ALL;

impl Gen {
    fn fresh(&mut self, prefix: &str) -> String {
        let n = self.next_name;
        self.next_name += 1;
        format!("{prefix}{n}")
    }

    fn risky(&mut self) -> bool {
        self.danger > 0 && self.rng.chance(self.danger)
    }

    fn int_ty(&mut self) -> Int {
        *self.rng.pick(&ALL_INTS)
    }

    // ---- Literals. ----------------------------------------------------------

    /// An integer literal: small values most of the time, edge values and
    /// random ones from the whole range otherwise.
    fn value_lit(&mut self, t: Int) -> Expr {
        let v = match self.rng.weighted(&[50, 30, 20]) {
            0 => self.rng.range((-5i128).max(t.min()), 10),
            1 => self.edge_value(t),
            _ => self.rng.range(t.min(), t.max()),
        };
        lit(t, v)
    }

    fn edge_value(&mut self, t: Int) -> i128 {
        let w = i128::from(t.bits());
        let cands = [
            t.min(),
            t.min() + 1,
            -2,
            -1,
            0,
            1,
            2,
            t.max() - 1,
            t.max(),
            w - 1,
            w,
            w + 1,
        ];
        let ok: Vec<i128> = cands.into_iter().filter(|&v| t.contains(v)).collect();
        *self.rng.pick(&ok)
    }

    /// A small non-negative literal of `t`, at most `max`.
    fn small_lit(&mut self, t: Int, max: i128) -> Expr {
        let v = self.rng.range(0, max);
        lit(t, v)
    }

    fn usize_lit(&mut self, v: u64) -> Expr {
        lit(Int::Usize, i128::from(v))
    }

    // ---- Scopes. ------------------------------------------------------------

    fn push_scope(&mut self) {
        self.scopes.push(Vec::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn declare(&mut self, v: Var) {
        if let Some(s) = self.scopes.last_mut() {
            s.push(v);
        }
    }

    fn local(&mut self, name: &str, ty: Ty, min_len: u64) {
        self.declare(Var {
            name: name.to_string(),
            ty,
            assignable: true,
            min_len,
            bound: None,
        });
    }

    /// Every variable that may be mentioned here, constants included.
    fn visible(&self) -> Vec<Var> {
        let mut out: Vec<Var> = self
            .prog
            .consts
            .iter()
            .map(|c| Var {
                name: c.name.clone(),
                ty: c.ty.clone(),
                assignable: false,
                min_len: 0,
                bound: None,
            })
            .collect();
        for s in &self.scopes {
            for v in s {
                if !self.hidden.contains(&v.name) {
                    out.push(v.clone());
                }
            }
        }
        out
    }

    /// Binds `init` to a fresh local just before the current statement and
    /// returns the local.
    fn bind(&mut self, ty: Ty, init: Expr) -> Expr {
        let min_len = match &init.kind {
            ExprKind::VecLit { elems, .. } => elems.len() as u64,
            _ => 0,
        };
        let name = self.fresh("t");
        self.pre.push(st(StmtKind::Let {
            name: name.clone(),
            ty: ty.clone(),
            init,
        }));
        self.local(&name, ty, min_len);
        var(&name)
    }

    // ---- Types. -------------------------------------------------------------

    fn len_value(&self, l: &Len) -> u64 {
        match l {
            Len::Lit(n) => *n,
            Len::Const(c) => self
                .prog
                .consts
                .iter()
                .find(|k| &k.name == c)
                .and_then(|k| match k.value.kind {
                    ExprKind::Int { value, .. } => u64::try_from(value).ok(),
                    _ => None,
                })
                .unwrap_or(0),
        }
    }

    fn struct_fields(&self, name: &str) -> Option<Vec<Field>> {
        match self.prog.type_def(name) {
            Some(TypeDef::Struct { fields, .. }) => Some(fields.clone()),
            _ => None,
        }
    }

    fn enum_variants(&self, name: &str) -> Option<Vec<(String, i128)>> {
        match self.prog.type_def(name) {
            Some(TypeDef::Enum { variants, .. }) => Some(variants.clone()),
            _ => None,
        }
    }

    fn struct_names(&self) -> Vec<String> {
        self.prog
            .types
            .iter()
            .filter_map(|t| match t {
                TypeDef::Struct { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect()
    }

    fn enum_names(&self) -> Vec<String> {
        self.prog
            .types
            .iter()
            .filter_map(|t| match t {
                TypeDef::Enum { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect()
    }

    /// An array length: a literal, or a `usize` constant between 1 and 4.
    fn array_len(&mut self) -> Len {
        let consts: Vec<String> = self
            .prog
            .consts
            .iter()
            .filter(|c| {
                c.ty == Ty::Int(Int::Usize)
                    && matches!(c.value.kind, ExprKind::Int { value, .. } if (1..=4).contains(&value))
            })
            .map(|c| c.name.clone())
            .collect();
        if !consts.is_empty() && self.rng.chance(400) {
            Len::Const(self.rng.pick(&consts).clone())
        } else {
            Len::Lit(self.rng.range(1, 4) as u64)
        }
    }

    /// The element type of a container: an integer, sometimes a struct.
    fn elem_ty(&mut self) -> Ty {
        let structs = self.struct_names();
        if !structs.is_empty() && self.rng.chance(200) {
            Ty::Named(self.rng.pick(&structs).clone())
        } else {
            Ty::Int(self.int_ty())
        }
    }

    /// A type for a local.
    fn local_ty(&mut self) -> Ty {
        let structs = self.struct_names();
        let enums = self.enum_names();
        let w = [
            50,
            10,
            if structs.is_empty() { 0 } else { 10 },
            if enums.is_empty() { 0 } else { 6 },
            10,
            8,
            7,
        ];
        match self.rng.weighted(&w) {
            0 => Ty::Int(self.int_ty()),
            1 => Ty::Bool,
            2 => Ty::Named(self.rng.pick(&structs).clone()),
            3 => Ty::Named(self.rng.pick(&enums).clone()),
            4 => {
                let e = self.elem_ty();
                Ty::Array(Box::new(e), self.array_len())
            }
            5 => Ty::Vec(Box::new(self.elem_ty())),
            _ => Ty::Option(Box::new(Ty::Int(self.int_ty()))),
        }
    }

    // ---- Paths. -------------------------------------------------------------

    /// The paths below `ty` (fields and indices), appended to `out`.
    fn walk(&self, base: &Path, ty: &Ty, min_len: u64, depth: u32, out: &mut Vec<Path>) {
        if depth > 3 {
            return;
        }
        let child = |step: Step, t: Ty, out: &mut Vec<Path>| {
            let mut p = base.clone();
            p.steps.push(step);
            p.ty = t.clone();
            out.push(p.clone());
            self.walk(&p, &t, 0, depth + 1, out);
        };
        match ty {
            Ty::Named(n) => {
                if let Some(fields) = self.struct_fields(n) {
                    for f in fields {
                        child(Step::Field(f.name.clone()), f.ty.clone(), out);
                    }
                }
            }
            Ty::Array(e, l) => {
                let n = self.len_value(l);
                if n > 0 {
                    child(Step::Index(n), (**e).clone(), out);
                }
            }
            Ty::Vec(e) | Ty::Slice { elem: e, .. } if min_len > 0 && base.steps.is_empty() => {
                child(Step::Index(min_len), (**e).clone(), out);
            }
            _ => {}
        }
    }

    /// Every value reachable from the visible variables (`places == false`)
    /// or every place the program may assign or borrow `&mut`
    /// (`places == true`).
    fn paths(&self, places: bool) -> Vec<Path> {
        let mut out = Vec::new();
        for v in self.visible() {
            let (whole, inner, is_ref) = match &v.ty {
                Ty::Ref { inner, mutable } => (!places || *mutable, (**inner).clone(), true),
                Ty::Slice { .. } => (!places, v.ty.clone(), false),
                t => (!places || v.assignable, t.clone(), false),
            };
            let reachable = match &v.ty {
                Ty::Ref { mutable, .. } | Ty::Slice { mutable, .. } => !places || *mutable,
                _ => !places || v.assignable,
            };
            let base = Path {
                root: v.name.clone(),
                root_is_ref: is_ref,
                steps: Vec::new(),
                ty: inner.clone(),
            };
            if whole {
                out.push(base.clone());
            }
            if reachable {
                self.walk(&base, &inner, v.min_len, 0, &mut out);
            }
        }
        out
    }

    fn paths_of(&self, places: bool, ty: &Ty) -> Vec<Path> {
        self.paths(places)
            .into_iter()
            .filter(|p| &p.ty == ty)
            .collect()
    }

    /// The expression for a path; indices are generated here. For a place,
    /// the root is hidden while its indices are generated (§6.3: a mutable
    /// place does not mention its own root).
    fn materialize(&mut self, p: &Path, place: bool, depth: u32) -> Expr {
        let mut e = var(&p.root);
        if p.steps.is_empty() {
            return if p.root_is_ref {
                mk(ExprKind::Deref(Box::new(e)))
            } else {
                e
            };
        }
        if place {
            self.hidden.push(p.root.clone());
        }
        for s in &p.steps {
            e = match s {
                Step::Field(f) => mk(ExprKind::Field {
                    e: Box::new(e),
                    name: f.clone(),
                }),
                Step::Index(n) => {
                    let idx = self.index_expr(&e, *n, depth);
                    mk(ExprKind::Index {
                        e: Box::new(e),
                        idx: Box::new(idx),
                    })
                }
            };
        }
        if place {
            self.hidden.pop();
        }
        e
    }

    /// An index into `container`, which holds at least `n > 0` elements:
    /// in range unless the program takes a risk.
    fn index_expr(&mut self, container: &Expr, n: u64, depth: u32) -> Expr {
        if self.risky() {
            let k = n + self.rng.below(3);
            return self.usize_lit(k);
        }
        let bounded: Vec<String> = self
            .visible()
            .into_iter()
            .filter(|v| match &v.bound {
                Some(IdxBound::Below(b)) => *b <= n,
                Some(IdxBound::LenOf(c)) => c == container,
                None => false,
            })
            .map(|v| v.name)
            .collect();
        match self
            .rng
            .weighted(&[45, if bounded.is_empty() { 0 } else { 35 }, 20])
        {
            0 => {
                let k = self.rng.below(n);
                self.usize_lit(k)
            }
            1 => var(self.rng.pick(&bounded)),
            _ => {
                let e = self.int_expr(Int::Usize, depth.saturating_sub(2));
                bin(BinOp::Rem, e, self.usize_lit(n))
            }
        }
    }

    // ---- Expressions. -------------------------------------------------------

    /// An expression of type `ty` with no call in it (calls are bound to
    /// locals first, see [`Gen::bind`]).
    fn expr(&mut self, ty: &Ty, depth: u32) -> Expr {
        match ty {
            Ty::Int(t) => self.int_expr(*t, depth),
            Ty::Bool => self.bool_expr(depth),
            Ty::Named(n) => {
                if self.struct_fields(n).is_some() {
                    self.struct_expr(n, depth)
                } else {
                    self.enum_expr(n, depth)
                }
            }
            Ty::Option(inner) => self.option_expr(inner, depth),
            Ty::Array(e, l) => self.array_expr(e, l, depth),
            Ty::Vec(e) => self.vec_expr(e, depth).0,
            other => unreachable!("the generator makes no value of type {other:?}"),
        }
    }

    /// A read of a visible value of type `ty`, if there is one.
    fn read(&mut self, ty: &Ty, depth: u32) -> Option<Expr> {
        let mut ps = self.paths_of(false, ty);
        if depth == 0 {
            // No index at the bottom, so that `a[b[c[..]]]` cannot nest
            // without end.
            ps.retain(|p| !p.steps.iter().any(|s| matches!(s, Step::Index(_))));
        }
        if ps.is_empty() {
            return None;
        }
        let p = self.rng.pick(&ps).clone();
        Some(self.materialize(&p, false, depth))
    }

    /// A call of a function returning `ty`, bound to a fresh local.
    fn call_value(&mut self, ty: &Ty) -> Option<Expr> {
        let cands: Vec<usize> = (0..self.callable)
            .filter(|&i| &self.sigs[i].ret == ty)
            .collect();
        if cands.is_empty() {
            return None;
        }
        let i = *self.rng.pick(&cands);
        let c = self.call(i);
        Some(self.bind(ty.clone(), c))
    }

    /// An integer expression that is not a literal: a read, or a literal
    /// bound to a local when nothing of the type is in scope.
    fn int_nonlit(&mut self, t: Int, depth: u32) -> Expr {
        let e = self.int_expr(t, depth);
        if !is_lit(&e) {
            return e;
        }
        if let Some(r) = self.read(&Ty::Int(t), depth) {
            return r;
        }
        self.bind(Ty::Int(t), e)
    }

    /// A non-literal integer expression whose type Rust knows without
    /// looking at the context: for the receiver of a `wrapping_*` method
    /// and the operand of a cast. Canonical Rust writes `i32` literals
    /// without a suffix, so an `i32` expression built only from literals
    /// (or from a `for` variable over a range with literal bounds) has an
    /// inferred type, and rustc infers it from there: a method on it is
    /// error E0689 (`(8 >> 2).wrapping_add(x)`), and a cast makes it the
    /// cast's target type (`(!(-2)) as usize` negates a `usize`, E0600;
    /// with other values it silently changes the arithmetic). So an `i32`
    /// one is a read of a variable with a declared type, or a fresh typed
    /// local; other types have suffixed literals and need no care.
    fn anchored(&mut self, t: Int, depth: u32) -> Expr {
        if t != Int::I32 {
            return self.int_nonlit(t, depth);
        }
        if self.rng.chance(700) {
            if let Some(r) = self.typed_read(t, depth) {
                return r;
            }
        }
        let e = self.int_expr(t, depth);
        self.bind(Ty::Int(t), e)
    }

    /// A read of a visible integer of type `t` whose type Rust knows (not
    /// an `i32` range variable, see [`Gen::anchored`]).
    fn typed_read(&mut self, t: Int, depth: u32) -> Option<Expr> {
        let mut ps = self.paths_of(false, &Ty::Int(t));
        ps.retain(|p| !self.inferred.contains(&p.root));
        if ps.is_empty() {
            return None;
        }
        let p = self.rng.pick(&ps).clone();
        Some(self.materialize(&p, false, depth))
    }

    fn int_expr(&mut self, t: Int, depth: u32) -> Expr {
        if depth == 0 {
            return match self.read(&Ty::Int(t), 0) {
                Some(r) if self.rng.chance(600) => r,
                _ => self.value_lit(t),
            };
        }
        let d = depth - 1;
        let has_opt = !self
            .paths_of(false, &Ty::Option(Box::new(Ty::Int(t))))
            .is_empty();
        let has_call = (0..self.callable).any(|i| self.sigs[i].ret == Ty::Int(t));
        let containers = self.containers(false);
        let w = [
            14, // literal
            22, // read
            16, // fallible arithmetic
            8,  // bit operations
            6,  // wrapping methods
            8,  // as cast
            4,  // checked cast
            if t == Int::Usize && !containers.is_empty() {
                6
            } else {
                0
            }, // len
            if has_opt { 5 } else { 0 }, // option
            3,  // cond
            if t.signed() { 3 } else { 0 }, // negation
            if has_call { 4 } else { 0 }, // call
            3,  // enum or bool cast
        ];
        match self.rng.weighted(&w) {
            0 => self.value_lit(t),
            1 => self
                .read(&Ty::Int(t), d)
                .unwrap_or_else(|| self.value_lit(t)),
            2 => self.arith(t, d),
            3 => {
                if self.rng.chance(200) {
                    let a = self.int_expr(t, d);
                    un(UnOp::BitNot, a)
                } else {
                    let op = *self.rng.pick(&[BinOp::BitAnd, BinOp::BitOr, BinOp::BitXor]);
                    let a = self.int_expr(t, d);
                    let b = self.int_expr(t, d);
                    bin(op, a, b)
                }
            }
            4 => {
                let recv = self.anchored(t, d);
                if self.rng.chance(200) {
                    method(recv, Method::WrappingNeg, vec![])
                } else {
                    let m = *self.rng.pick(&[
                        Method::WrappingAdd,
                        Method::WrappingSub,
                        Method::WrappingMul,
                    ]);
                    let a = self.int_expr(t, d);
                    method(recv, m, vec![a])
                }
            }
            5 => {
                let s = self.int_ty();
                let e = self.anchored(s, d);
                cast(CastKind::As, t, e)
            }
            6 => {
                let s = self.int_ty();
                let e = self.anchored(s, d);
                let e = if self.risky() {
                    e
                } else {
                    let m = self.small_lit(s, 63);
                    bin(BinOp::BitAnd, e, m)
                };
                cast(CastKind::Checked, t, e)
            }
            7 => {
                let (c, _) = self.rng.pick(&containers).clone();
                let e = self.materialize(&c, false, d);
                method(e, Method::Len, vec![])
            }
            8 => self.option_value(t, d),
            9 => {
                let c = self.bool_expr(d);
                let a = self.int_expr(t, d);
                let b = self.int_expr(t, d);
                mk(ExprKind::Cond {
                    c: Box::new(c),
                    t: Box::new(a),
                    f: Box::new(b),
                })
            }
            10 => {
                let a = self.int_nonlit(t, d);
                if self.risky() {
                    un(UnOp::Neg, a)
                } else {
                    let one = lit(t, 1);
                    un(UnOp::Neg, bin(BinOp::BitOr, a, one))
                }
            }
            11 => self
                .call_value(&Ty::Int(t))
                .unwrap_or_else(|| self.value_lit(t)),
            _ => {
                let enums = self.enum_names();
                let e = if !enums.is_empty() && self.rng.chance(500) {
                    let n = self.rng.pick(&enums).clone();
                    let e = self.enum_expr(&n, d);
                    if matches!(e.kind, ExprKind::Variant { .. }) && self.rng.chance(500) {
                        self.bind(Ty::Named(n), e)
                    } else {
                        e
                    }
                } else {
                    self.bool_expr(d)
                };
                cast(CastKind::As, t, e)
            }
        }
    }

    /// One of the operations that can abort (`+ - * / % << >>`): with
    /// masked operands that cannot make it abort, or (risky) raw ones.
    fn arith(&mut self, t: Int, d: u32) -> Expr {
        let op = *self.rng.pick(&[
            BinOp::Add,
            BinOp::Sub,
            BinOp::Mul,
            BinOp::Div,
            BinOp::Rem,
            BinOp::Shl,
            BinOp::Shr,
        ]);
        let a = self.int_expr(t, d);
        if self.risky() {
            let b = self.int_expr(t, d);
            return bin(op, a, b);
        }
        let shift_max = i128::from(t.bits() - 1);
        match op {
            BinOp::Add | BinOp::Mul => {
                let m = if op == BinOp::Add { 15 } else { 7 };
                let b = self.masked(t, m, d);
                let a = self.masked_expr(t, a, m);
                bin(op, a, b)
            }
            BinOp::Sub => {
                // (a | 16) - (b & 15) is at least 1 when unsigned, and at
                // least MIN + 1 when signed.
                let a = bin(BinOp::BitOr, a, lit(t, 16));
                let b = self.masked(t, 15, d);
                bin(op, a, b)
            }
            BinOp::Div | BinOp::Rem => {
                // A divisor in 1..=7: never zero, never -1.
                let b = if self.rng.chance(400) {
                    lit(t, self.rng.range(1, 7))
                } else {
                    let b = self.int_expr(t, d);
                    bin(BinOp::BitOr, bin(BinOp::BitAnd, b, lit(t, 7)), lit(t, 1))
                };
                bin(op, a, b)
            }
            _ => {
                let b = if self.rng.chance(400) {
                    lit(t, self.rng.range(0, shift_max))
                } else {
                    let b = self.int_expr(t, d);
                    bin(BinOp::BitAnd, b, lit(t, shift_max))
                };
                bin(op, a, b)
            }
        }
    }

    /// An operand in `0..=m`.
    fn masked(&mut self, t: Int, m: i128, d: u32) -> Expr {
        if self.rng.chance(350) {
            self.small_lit(t, m)
        } else {
            let e = self.int_expr(t, d);
            self.masked_expr(t, e, m)
        }
    }

    fn masked_expr(&mut self, t: Int, e: Expr, m: i128) -> Expr {
        match e.kind {
            ExprKind::Int { value, .. } if (0..=m).contains(&value) => e,
            _ => bin(BinOp::BitAnd, e, lit(t, m)),
        }
    }

    /// An integer from an option of `Option<t>`: `o.unwrap_or(d)`, a
    /// guarded `o.unwrap()`, or (risky) a bare `o.unwrap()`.
    fn option_value(&mut self, t: Int, d: u32) -> Expr {
        let ty = Ty::Option(Box::new(Ty::Int(t)));
        let o = match self.read(&ty, d) {
            Some(o) => o,
            None => return self.value_lit(t),
        };
        if self.risky() {
            return method(o, Method::Unwrap, vec![]);
        }
        let dflt = self.int_expr(t, d);
        if self.rng.chance(500) {
            method(o, Method::UnwrapOr, vec![dflt])
        } else {
            let test = method(o.clone(), Method::IsSome, vec![]);
            mk(ExprKind::Cond {
                c: Box::new(test),
                t: Box::new(method(o, Method::Unwrap, vec![])),
                f: Box::new(dflt),
            })
        }
    }

    /// The containers (arrays, vectors, slices) reachable from here, with
    /// their element types. With `places`, only those the program may
    /// mutate.
    fn containers(&self, places: bool) -> Vec<(Path, Ty)> {
        let mut out = Vec::new();
        for p in self.paths(places) {
            if let Ty::Array(e, _) | Ty::Vec(e) | Ty::Slice { elem: e, .. } = &p.ty {
                let e = (**e).clone();
                out.push((p, e));
            }
        }
        if places {
            // A `&mut [T]` parameter is not itself a place, but its elements
            // are: it may be iterated mutably or passed on.
            for v in self.visible() {
                if let Ty::Slice {
                    elem,
                    mutable: true,
                } = &v.ty
                {
                    out.push((
                        Path {
                            root: v.name.clone(),
                            root_is_ref: false,
                            steps: Vec::new(),
                            ty: v.ty.clone(),
                        },
                        (**elem).clone(),
                    ));
                }
            }
        }
        out
    }

    fn bool_expr(&mut self, depth: u32) -> Expr {
        if depth == 0 {
            return match self.read(&Ty::Bool, 0) {
                Some(r) if self.rng.chance(500) => r,
                _ => mk(ExprKind::Bool(self.rng.chance(500))),
            };
        }
        let d = depth - 1;
        let opts: Vec<Path> = self
            .paths(false)
            .into_iter()
            .filter(|p| matches!(p.ty, Ty::Option(_)))
            .collect();
        let containers = self.containers(false);
        let has_call = (0..self.callable).any(|i| self.sigs[i].ret == Ty::Bool);
        let enums = self.enum_names();
        let w = [
            5,
            12,
            35,
            12,
            6,
            if opts.is_empty() { 0 } else { 6 },
            if containers.is_empty() { 0 } else { 3 },
            if has_call { 4 } else { 0 },
            if enums.is_empty() { 0 } else { 6 },
            3,
        ];
        match self.rng.weighted(&w) {
            0 => mk(ExprKind::Bool(self.rng.chance(500))),
            1 => self
                .read(&Ty::Bool, d)
                .unwrap_or_else(|| mk(ExprKind::Bool(true))),
            2 => {
                let t = self.int_ty();
                let op = *self.rng.pick(&[
                    BinOp::Eq,
                    BinOp::Ne,
                    BinOp::Lt,
                    BinOp::Le,
                    BinOp::Gt,
                    BinOp::Ge,
                ]);
                let a = self.int_expr(t, d);
                let b = self.int_expr(t, d);
                bin(op, a, b)
            }
            3 => {
                let op = *self.rng.pick(&[BinOp::And, BinOp::Or]);
                let a = self.bool_expr(d);
                let b = self.bool_expr(d);
                bin(op, a, b)
            }
            4 => {
                let a = self.bool_expr(d);
                un(UnOp::Not, a)
            }
            5 => {
                let p = self.rng.pick(&opts).clone();
                let o = self.materialize(&p, false, d);
                method(o, Method::IsSome, vec![])
            }
            6 => {
                let (c, _) = self.rng.pick(&containers).clone();
                let e = self.materialize(&c, false, d);
                method(e, Method::IsEmpty, vec![])
            }
            7 => self
                .call_value(&Ty::Bool)
                .unwrap_or_else(|| mk(ExprKind::Bool(false))),
            8 => {
                let n = self.rng.pick(&enums).clone();
                let a = self.enum_expr(&n, d);
                let b = self.enum_expr(&n, d);
                let op = *self.rng.pick(&[BinOp::Eq, BinOp::Ne]);
                bin(op, a, b)
            }
            _ => {
                let op = *self.rng.pick(&[BinOp::Eq, BinOp::Ne]);
                let a = self.bool_expr(d);
                let b = self.bool_expr(d);
                bin(op, a, b)
            }
        }
    }

    fn struct_expr(&mut self, name: &str, depth: u32) -> Expr {
        let ty = Ty::Named(name.to_string());
        if depth > 0 && self.rng.chance(350) {
            if let Some(r) = self.read(&ty, depth - 1) {
                return r;
            }
        }
        if depth > 0 && self.rng.chance(150) {
            if let Some(c) = self.call_value(&ty) {
                return c;
            }
        }
        let fields = self.struct_fields(name).unwrap_or_default();
        let d = depth.saturating_sub(1);
        let fields = fields
            .into_iter()
            .map(|f| {
                let e = self.expr(&f.ty, d);
                (f.name, e)
            })
            .collect();
        mk(ExprKind::StructLit {
            name: name.to_string(),
            fields,
        })
    }

    fn enum_expr(&mut self, name: &str, depth: u32) -> Expr {
        let ty = Ty::Named(name.to_string());
        if depth > 0 && self.rng.chance(400) {
            if let Some(r) = self.read(&ty, depth - 1) {
                return r;
            }
        }
        if depth > 0 && self.rng.chance(100) {
            let c = self.bool_expr(depth - 1);
            let a = self.enum_expr(name, depth - 1);
            let b = self.enum_expr(name, depth - 1);
            return mk(ExprKind::Cond {
                c: Box::new(c),
                t: Box::new(a),
                f: Box::new(b),
            });
        }
        let vs = self.enum_variants(name).unwrap_or_default();
        let (v, _) = self.rng.pick(&vs).clone();
        mk(ExprKind::Variant {
            enum_name: name.to_string(),
            variant: v,
        })
    }

    fn option_expr(&mut self, inner: &Ty, depth: u32) -> Expr {
        let ty = Ty::Option(Box::new(inner.clone()));
        let d = depth.saturating_sub(1);
        match self.rng.weighted(&[50, 25, 15, 10]) {
            0 => {
                let e = self.expr(inner, d);
                mk(ExprKind::Some_(Box::new(e)))
            }
            1 => mk(ExprKind::None_(ty)),
            2 => match self.read(&ty, d) {
                Some(r) => r,
                None => mk(ExprKind::None_(ty)),
            },
            _ => self
                .call_value(&ty)
                .unwrap_or_else(|| mk(ExprKind::None_(ty))),
        }
    }

    fn array_expr(&mut self, elem: &Ty, len: &Len, depth: u32) -> Expr {
        let ty = Ty::Array(Box::new(elem.clone()), len.clone());
        let d = depth.saturating_sub(1);
        if depth > 0 && self.rng.chance(200) {
            if let Some(r) = self.read(&ty, d) {
                return r;
            }
        }
        let n = self.len_value(len);
        if matches!(len, Len::Const(_)) || self.rng.chance(250) {
            let value = self.expr(elem, d);
            return mk(ExprKind::ArrayRepeat {
                elem: elem.clone(),
                value: Box::new(value),
                len: len.clone(),
            });
        }
        let elems = (0..n).map(|_| self.expr(elem, d)).collect();
        mk(ExprKind::ArrayLit {
            elem: elem.clone(),
            elems,
        })
    }

    /// A vector literal and the length it starts with.
    fn vec_expr(&mut self, elem: &Ty, depth: u32) -> (Expr, u64) {
        let d = depth.saturating_sub(1);
        if self.rng.chance(250) {
            let n = self.rng.below(5);
            let value = self.expr(elem, d);
            let e = mk(ExprKind::VecRepeat {
                elem: elem.clone(),
                value: Box::new(value),
                count: Box::new(self.usize_lit(n)),
            });
            return (e, n);
        }
        let n = self.rng.below(5);
        let elems = (0..n).map(|_| self.expr(elem, d)).collect();
        (
            mk(ExprKind::VecLit {
                elem: elem.clone(),
                elems,
            }),
            n,
        )
    }

    // ---- Calls. -------------------------------------------------------------

    /// A call of `sigs[i]`, its arguments obeying §6.3: the `&mut` roots are
    /// chosen first and are hidden while every other argument is built.
    fn call(&mut self, i: usize) -> Expr {
        let sig = self.sigs[i].clone();
        let depth = 2;
        let mark = self.hidden.len();
        let mut args: Vec<Option<Expr>> = vec![None; sig.params.len()];
        // First, pick the mutable places (roots distinct from each other).
        let mut chosen: Vec<(usize, Path, bool)> = Vec::new();
        for (k, (p, min_len)) in sig.params.iter().enumerate() {
            let pick = match &p.ty {
                Ty::Ref {
                    inner,
                    mutable: true,
                } => self.mut_ref_target(inner),
                Ty::Slice {
                    elem,
                    mutable: true,
                } => self.mut_slice_target(elem, *min_len),
                _ => continue,
            };
            match pick {
                Some((path, through)) => {
                    self.hidden.push(path.root.clone());
                    chosen.push((k, path, through));
                }
                None => {
                    // Nothing suitable in scope: a fresh local to borrow.
                    let (path, through) = self.fresh_target(&p.ty, *min_len);
                    self.hidden.push(path.root.clone());
                    chosen.push((k, path, through));
                }
            }
        }
        // Then materialise them, with every chosen root hidden.
        for (k, path, through) in &chosen {
            let e = if *through {
                var(&path.root)
            } else {
                let e = self.materialize(path, true, depth);
                pass_ref(true, e)
            };
            args[*k] = Some(e);
        }
        // Then the other arguments, still without the chosen roots.
        for (k, (p, min_len)) in sig.params.iter().enumerate() {
            if args[k].is_some() {
                continue;
            }
            let e = match &p.ty {
                Ty::Ref {
                    inner,
                    mutable: false,
                } => self.shared_ref_arg(&p.ty, inner, depth),
                Ty::Slice {
                    elem,
                    mutable: false,
                } => self.shared_slice_arg(&p.ty, elem, *min_len, depth),
                t => self.expr(t, depth),
            };
            args[k] = Some(e);
        }
        self.hidden.truncate(mark);
        mk(ExprKind::Call {
            func: sig.name,
            // Every parameter got an argument above.
            args: args.into_iter().flatten().collect(),
        })
    }

    /// A target for a `&mut T` argument: a place of type `T` (borrowed), or
    /// a variable of type `&mut T` passed through (`true`).
    fn mut_ref_target(&mut self, inner: &Ty) -> Option<(Path, bool)> {
        let want = Ty::Ref {
            inner: Box::new(inner.clone()),
            mutable: true,
        };
        let through: Vec<Path> = self
            .visible()
            .into_iter()
            .filter(|v| v.ty == want)
            .map(|v| Path {
                root: v.name,
                root_is_ref: true,
                steps: Vec::new(),
                ty: want.clone(),
            })
            .collect();
        let places: Vec<Path> = self
            .paths_of(true, inner)
            .into_iter()
            .filter(|p| !(p.root_is_ref && p.steps.is_empty()))
            .collect();
        if !through.is_empty() && (places.is_empty() || self.rng.chance(400)) {
            return Some((self.rng.pick(&through).clone(), true));
        }
        if places.is_empty() || self.rng.chance(150) {
            return None;
        }
        Some((self.rng.pick(&places).clone(), false))
    }

    /// A target for a `&mut [T]` argument of at least `min_len` elements
    /// (risky programs sometimes pass a shorter one).
    fn mut_slice_target(&mut self, elem: &Ty, min_len: u64) -> Option<(Path, bool)> {
        let want = Ty::Slice {
            elem: Box::new(elem.clone()),
            mutable: true,
        };
        let risky = self.risky();
        let cands: Vec<(Path, bool)> = self
            .containers(true)
            .into_iter()
            .filter(|(p, e)| e == elem && (risky || self.known_len(p) >= min_len))
            .filter(|(p, _)| match &p.ty {
                Ty::Slice { .. } => p.ty == want && p.steps.is_empty(),
                _ => true,
            })
            .map(|(p, _)| {
                let through = matches!(p.ty, Ty::Slice { .. });
                (p, through)
            })
            .collect();
        if cands.is_empty() || self.rng.chance(150) {
            return None;
        }
        Some(self.rng.pick(&cands).clone())
    }

    /// The length a container path is known to have at least.
    fn known_len(&self, p: &Path) -> u64 {
        match &p.ty {
            Ty::Array(_, l) => self.len_value(l),
            Ty::Vec(_) | Ty::Slice { .. } if p.steps.is_empty() => self
                .visible()
                .iter()
                .find(|v| v.name == p.root)
                .map_or(0, |v| v.min_len),
            _ => 0,
        }
    }

    /// A fresh local to pass as a `&mut` argument: `&mut T` gets a new `T`,
    /// `&mut [T]` a new array of the needed length.
    fn fresh_target(&mut self, ty: &Ty, min_len: u64) -> (Path, bool) {
        let target = match ty {
            Ty::Ref { inner, .. } => (**inner).clone(),
            Ty::Slice { elem, .. } => Ty::Array(elem.clone(), Len::Lit(min_len.max(1))),
            other => other.clone(),
        };
        let init = self.expr(&target, 2);
        let v = self.bind(target.clone(), init);
        let root = root_of(&v).unwrap_or_default().to_string();
        (
            Path {
                root,
                root_is_ref: false,
                steps: Vec::new(),
                ty: target,
            },
            false,
        )
    }

    fn shared_ref_arg(&mut self, want: &Ty, inner: &Ty, depth: u32) -> Expr {
        let through: Vec<String> = self
            .visible()
            .into_iter()
            .filter(|v| &v.ty == want)
            .map(|v| v.name)
            .collect();
        if !through.is_empty() && self.rng.chance(400) {
            return var(self.rng.pick(&through));
        }
        let e = self.expr(inner, depth);
        pass_ref(false, e)
    }

    fn shared_slice_arg(&mut self, want: &Ty, elem: &Ty, min_len: u64, depth: u32) -> Expr {
        let risky = self.risky();
        let cands: Vec<Path> = self
            .containers(false)
            .into_iter()
            .filter(|(p, e)| e == elem && (risky || self.known_len(p) >= min_len))
            .filter(|(p, _)| match &p.ty {
                Ty::Slice { .. } => &p.ty == want && p.steps.is_empty(),
                _ => true,
            })
            .map(|(p, _)| p)
            .collect();
        if cands.is_empty() || self.rng.chance(100) {
            let ty = Ty::Array(Box::new(elem.clone()), Len::Lit(min_len.max(1)));
            let init = self.expr(&ty, depth);
            let v = self.bind(ty, init);
            return borrow(false, v);
        }
        let p = self.rng.pick(&cands).clone();
        let e = self.materialize(&p, false, depth);
        if matches!(p.ty, Ty::Slice { .. }) {
            e
        } else {
            borrow(false, e)
        }
    }

    // ---- Statements. --------------------------------------------------------

    /// A block of statements; `depth` counts the blocks around it.
    fn block(&mut self, depth: u32) -> Block {
        self.push_scope();
        let n = self.rng.range(1, self.cfg.max_stmts as i128) as usize;
        let mut stmts = Vec::new();
        for _ in 0..n {
            self.stmt_into(depth, &mut stmts);
        }
        // Sometimes end the block with a jump (always the last statement).
        let saved = std::mem::take(&mut self.pre);
        let jump = self.jump(200);
        stmts.append(&mut self.pre);
        self.pre = saved;
        stmts.extend(jump);
        self.pop_scope();
        Block { stmts }
    }

    /// Generates one statement (and the `let`s it needs) into `out`.
    fn stmt_into(&mut self, depth: u32, out: &mut Vec<Stmt>) {
        let saved = std::mem::take(&mut self.pre);
        let ss = self.stmt(depth);
        out.append(&mut self.pre);
        self.pre = saved;
        out.extend(ss);
    }

    /// `break`, `continue` or `return`, with probability `per_mille`, where
    /// allowed.
    fn jump(&mut self, per_mille: u32) -> Option<Stmt> {
        if !self.rng.chance(per_mille) {
            return None;
        }
        let can_loop_jump = self.loops > 0 && !self.in_match;
        if !can_loop_jump {
            // Outside a loop only `return` is possible; keep early returns
            // rare, or most of a body would be cut off.
            return self.rng.chance(250).then(|| self.return_stmt());
        }
        match self.rng.weighted(&[4, 3, 1]) {
            0 => Some(st(StmtKind::Break)),
            1 => Some(st(StmtKind::Continue)),
            _ => Some(self.return_stmt()),
        }
    }

    fn return_stmt(&mut self) -> Stmt {
        if self.is_main {
            let e = self.exit_expr();
            return st(StmtKind::Return(Some(e)));
        }
        match self.ret.clone() {
            Ty::Unit => st(StmtKind::Return(None)),
            t => {
                let e = self.expr(&t, 2);
                st(StmtKind::Return(Some(e)))
            }
        }
    }

    /// `main`'s exit code: a value of the program folded into `0..=100`
    /// with operations that cannot abort.
    fn exit_expr(&mut self) -> Expr {
        let mut parts = Vec::new();
        for _ in 0..3 {
            let t = self.int_ty();
            if let Some(r) = self.typed_read(t, 1) {
                parts.push(cast(CastKind::As, Int::I64, r));
            }
        }
        let Some(mut acc) = parts.pop() else {
            return lit(Int::I32, self.rng.range(0, 100));
        };
        for p in parts {
            acc = method(acc, Method::WrappingAdd, vec![p]);
        }
        let byte = cast(CastKind::As, Int::U8, acc);
        cast(
            CastKind::As,
            Int::I32,
            bin(BinOp::Rem, byte, lit(Int::U8, 101)),
        )
    }

    fn print_label(&mut self, label: &str) -> Stmt {
        // Now and then a label with characters that need escaping.
        let text = if self.rng.chance(40) {
            format!("{label}\t\"\\ = ")
        } else {
            format!("{label} = ")
        };
        st(StmtKind::Expr(builtin(
            Builtin::Print,
            vec![mk(ExprKind::Str(text))],
        )))
    }

    /// Statements that print the value of `e` (of type `ty`), if it is
    /// printable directly or through a field, a length or a cast.
    fn show(&mut self, label: &str, e: Expr, ty: &Ty) -> Vec<Stmt> {
        // A field base or method receiver is read through an automatic
        // reference in both languages: a reference variable there is
        // written bare, never `Deref`.
        let place = match &e.kind {
            ExprKind::Deref(inner) if matches!(inner.kind, ExprKind::Var(_)) => (**inner).clone(),
            _ => e.clone(),
        };
        let value = match ty {
            Ty::Int(_) | Ty::Bool => Some(e),
            Ty::Named(n) => {
                if let Some(fields) = self.struct_fields(n) {
                    fields.iter().find(|f| matches!(f.ty, Ty::Int(_))).map(|f| {
                        mk(ExprKind::Field {
                            e: Box::new(place.clone()),
                            name: f.name.clone(),
                        })
                    })
                } else {
                    let t = self.int_ty();
                    Some(cast(CastKind::As, t, e))
                }
            }
            Ty::Option(_) => Some(method(place, Method::IsSome, vec![])),
            Ty::Array(..) | Ty::Vec(_) => Some(method(place, Method::Len, vec![])),
            _ => None,
        };
        let Some(value) = value else {
            return Vec::new();
        };
        let f = if self.rng.chance(900) {
            Builtin::Println
        } else {
            Builtin::Print
        };
        vec![
            self.print_label(label),
            st(StmtKind::Expr(builtin(f, vec![print_arg(value)]))),
        ]
    }

    fn stmt(&mut self, depth: u32) -> Vec<Stmt> {
        let nest = depth < self.cfg.max_block_depth;
        // A vector is never assigned as a whole: its length only grows, which
        // keeps the known lower bounds on lengths true.
        let places: Vec<Path> = self
            .paths(true)
            .into_iter()
            .filter(|p| !matches!(p.ty, Ty::Vec(_)))
            .collect();
        let vecs: Vec<Var> = self
            .visible()
            .into_iter()
            .filter(|v| v.assignable && matches!(v.ty, Ty::Vec(_)))
            .collect();
        let containers = self.containers(false);
        let enums = self.enum_names();
        let has_unit_call = (0..self.callable).any(|i| self.sigs[i].ret == Ty::Unit);
        let w = [
            30,                                                 // let
            if places.is_empty() { 0 } else { 18 },             // assign
            12,                                                 // print
            if nest { 10 } else { 0 },                          // if
            if nest { 5 } else { 0 },                           // while
            if nest { 3 } else { 0 },                           // loop
            if nest { 6 } else { 0 },                           // for range
            if nest && !containers.is_empty() { 7 } else { 0 }, // for each
            if nest { 5 } else { 0 },                           // match int
            if nest && !enums.is_empty() { 4 } else { 0 },      // match enum
            if self.callable > 0 { 6 } else { 0 },              // call statement
            if vecs.is_empty() { 0 } else { 6 },                // push
            if self.danger > 0 { 2 } else { 0 },                // abort
            if self.loops > 0 && !self.in_match && nest {
                6
            } else {
                0
            }, // guarded jump
            if nest { 1 } else { 0 },                           // block
            if has_unit_call { 3 } else { 0 },                  // unit call
        ];
        match self.rng.weighted(&w) {
            0 => self.let_stmt(),
            1 => {
                let p = self.rng.pick(&places).clone();
                let place = self.materialize(&p, true, 2);
                let value = self.assigned_value(&p.ty);
                let mut out = vec![st(StmtKind::Assign {
                    place: place.clone(),
                    value,
                })];
                if self.rng.chance(500) {
                    let label = root_of(&place).unwrap_or("place").to_string();
                    out.extend(self.show(&label, place, &p.ty));
                }
                out
            }
            2 => {
                // Only types whose literals Rust can type on their own:
                // `None.is_some()` and `vec![].len()` would not compile.
                let t = loop {
                    let t = self.local_ty();
                    if matches!(t, Ty::Int(_) | Ty::Bool | Ty::Named(_)) {
                        break t;
                    }
                };
                let e = self.expr(&t, 2);
                let label = "value".to_string();
                let mut out = self.show(&label, e, &t);
                if out.is_empty() {
                    out.push(self.print_label("nothing"));
                }
                out
            }
            3 => vec![self.if_stmt(depth, 2)],
            4 => self.while_stmt(depth),
            5 => self.loop_stmt(depth),
            6 => vec![self.for_range(depth)],
            7 => vec![self.for_each(depth)],
            8 => vec![self.match_int(depth)],
            9 => vec![self.match_enum(depth)],
            10 => {
                let i = self.rng.below(self.callable as u64) as usize;
                let c = self.call(i);
                vec![st(StmtKind::Expr(c))]
            }
            11 => {
                let v = self.rng.pick(&vecs).clone();
                let Ty::Vec(elem) = &v.ty else {
                    unreachable!("filtered to vectors")
                };
                self.hidden.push(v.name.clone());
                let x = self.expr(elem, 2);
                self.hidden.pop();
                vec![st(StmtKind::Expr(method(
                    var(&v.name),
                    Method::Push,
                    vec![x],
                )))]
            }
            12 => {
                let c = self.bool_expr(2);
                let abort = st(StmtKind::Expr(builtin(Builtin::Abort, vec![])));
                let say = st(StmtKind::Expr(builtin(
                    Builtin::Println,
                    vec![mk(ExprKind::Str("giving up".into()))],
                )));
                vec![st(StmtKind::If {
                    cond: c,
                    then: Block {
                        stmts: vec![say, abort],
                    },
                    els: None,
                })]
            }
            13 => {
                let c = self.bool_expr(2);
                let j = if self.rng.chance(500) {
                    StmtKind::Break
                } else {
                    StmtKind::Continue
                };
                vec![st(StmtKind::If {
                    cond: c,
                    then: Block { stmts: vec![st(j)] },
                    els: None,
                })]
            }
            14 => vec![st(StmtKind::Block(self.block(depth + 1)))],
            _ => {
                let units: Vec<usize> = (0..self.callable)
                    .filter(|&i| self.sigs[i].ret == Ty::Unit)
                    .collect();
                let i = *self.rng.pick(&units);
                let c = self.call(i);
                vec![st(StmtKind::Expr(c))]
            }
        }
    }

    /// The right side of an assignment: an expression, or a call of a
    /// function returning the type (assignment is sequenced, §6.4).
    fn assigned_value(&mut self, ty: &Ty) -> Expr {
        let cands: Vec<usize> = (0..self.callable)
            .filter(|&i| &self.sigs[i].ret == ty)
            .collect();
        if !cands.is_empty() && self.rng.chance(200) {
            let i = *self.rng.pick(&cands);
            return self.call(i);
        }
        self.expr(ty, self.cfg.max_expr_depth)
    }

    fn let_stmt(&mut self) -> Vec<Stmt> {
        // A call's result, now and then.
        let calls: Vec<usize> = (0..self.callable)
            .filter(|&i| self.sigs[i].ret != Ty::Unit)
            .collect();
        let (ty, init, min_len) = if !calls.is_empty() && self.rng.chance(200) {
            let i = *self.rng.pick(&calls);
            let ty = self.sigs[i].ret.clone();
            (ty, self.call(i), 0)
        } else {
            let ty = self.local_ty();
            match &ty {
                Ty::Vec(e) => {
                    let (init, n) = self.vec_expr(e, 2);
                    (ty, init, n)
                }
                _ => {
                    let init = self.expr(&ty, self.cfg.max_expr_depth);
                    (ty, init, 0)
                }
            }
        };
        let name = self.fresh("l");
        let mut out = vec![st(StmtKind::Let {
            name: name.clone(),
            ty: ty.clone(),
            init,
        })];
        self.local(&name, ty.clone(), min_len);
        if self.rng.chance(700) {
            out.extend(self.show(&name, var(&name), &ty));
        }
        out
    }

    fn if_stmt(&mut self, depth: u32, chain: u32) -> Stmt {
        let cond = self.bool_expr(self.cfg.max_expr_depth);
        let then = self.block(depth + 1);
        let els = match self.rng.weighted(&[45, 35, if chain > 0 { 20 } else { 0 }]) {
            0 => None,
            1 => Some(self.block(depth + 1)),
            _ => {
                // `else if`: the else block holds only an `if`. Its
                // condition's `let`s would land in the else block, so they
                // are generated with an empty pending list and kept there.
                self.push_scope();
                let saved = std::mem::take(&mut self.pre);
                let inner = self.if_stmt(depth, chain - 1);
                let mut stmts = std::mem::replace(&mut self.pre, saved);
                stmts.push(inner);
                self.pop_scope();
                Some(Block { stmts })
            }
        };
        st(StmtKind::If { cond, then, els })
    }

    /// Runs `f` as the body of a loop: `break` and `continue` are allowed
    /// again even inside a `match` arm.
    fn in_loop<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved = self.in_match;
        self.in_match = false;
        self.loops += 1;
        let r = f(self);
        self.loops -= 1;
        self.in_match = saved;
        r
    }

    /// A counter for a bounded loop: its `let` goes to the pending list
    /// (before any `let` the loop condition needs); returns its name and
    /// type, and the bound.
    fn counter(&mut self) -> (String, Int, Expr) {
        let t = self.int_ty();
        let name = self.fresh("k");
        let start = self.rng.range(0, 1);
        let bound = lit(t, self.rng.range(0, 5));
        self.pre.push(st(StmtKind::Let {
            name: name.clone(),
            ty: Ty::Int(t),
            init: lit(t, start),
        }));
        // Readable but not assignable by the body.
        self.declare(Var {
            name: name.clone(),
            ty: Ty::Int(t),
            assignable: false,
            min_len: 0,
            bound: None,
        });
        (name, t, bound)
    }

    fn bump(name: &str, t: Int) -> Stmt {
        st(StmtKind::Assign {
            place: var(name),
            value: bin(BinOp::Add, var(name), lit(t, 1)),
        })
    }

    /// `let k = 0; while k < n [&& c] { k = k + 1; .. }`.
    fn while_stmt(&mut self, depth: u32) -> Vec<Stmt> {
        let (k, t, bound) = self.counter();
        let test = bin(BinOp::Lt, var(&k), bound);
        let cond = if self.rng.chance(300) {
            let c = self.bool_expr(2);
            bin(BinOp::And, test, c)
        } else {
            test
        };
        let mut body = self.in_loop(|g| g.block(depth + 1));
        body.stmts.insert(0, Self::bump(&k, t));
        vec![st(StmtKind::While { cond, body })]
    }

    /// `let k = 0; loop { if k >= n { break; } k = k + 1; .. }`.
    fn loop_stmt(&mut self, depth: u32) -> Vec<Stmt> {
        let (k, t, bound) = self.counter();
        let exit = st(StmtKind::If {
            cond: bin(BinOp::Ge, var(&k), bound),
            then: Block {
                stmts: vec![st(StmtKind::Break)],
            },
            els: None,
        });
        let mut body = self.in_loop(|g| g.block(depth + 1));
        body.stmts.insert(0, Self::bump(&k, t));
        body.stmts.insert(0, exit);
        vec![st(StmtKind::Loop { body })]
    }

    /// `for i in a..b`, with literal bounds a few apart, or
    /// `for i in 0..c.len()`.
    fn for_range(&mut self, depth: u32) -> Stmt {
        let name = self.fresh("i");
        let containers: Vec<(Path, Ty)> = self.containers(false);
        let (t, start, end, bound) = if !containers.is_empty() && self.rng.chance(300) {
            let (c, _) = self.rng.pick(&containers).clone();
            let ce = self.materialize(&c, false, 1);
            let len = method(ce.clone(), Method::Len, vec![]);
            (
                Int::Usize,
                self.usize_lit(0),
                len,
                Some(IdxBound::LenOf(ce)),
            )
        } else {
            let t = self.int_ty();
            let lo = if t.signed() { -3 } else { 0 };
            let a = self.rng.range(lo, 3);
            let b = if self.rng.chance(80) {
                a - self.rng.range(0, 2)
            } else {
                a + self.rng.range(0, 5)
            };
            let b = b.max(t.min());
            let bound = if t == Int::Usize {
                Some(IdxBound::Below(b as u64))
            } else {
                None
            };
            (t, lit(t, a), lit(t, b), bound)
        };
        if t == Int::I32 {
            self.inferred.push(name.clone());
        }
        let body = self.in_loop(|g| {
            g.push_scope();
            g.declare(Var {
                name: name.clone(),
                ty: Ty::Int(t),
                assignable: false,
                min_len: 0,
                bound,
            });
            let b = g.block(depth + 1);
            g.pop_scope();
            b
        });
        st(StmtKind::ForRange {
            var: name,
            ty: t,
            start,
            end,
            body,
        })
    }

    /// `for x in c.iter() / .iter().copied() / .iter_mut()`, with the
    /// container's root hidden in the body (§6.2, iterator invalidation).
    fn for_each(&mut self, depth: u32) -> Stmt {
        let kind = *self
            .rng
            .pick(&[ForEachKind::Ref, ForEachKind::Copied, ForEachKind::Mut]);
        let mutable = kind == ForEachKind::Mut;
        let mut cands = self.containers(mutable);
        if cands.is_empty() {
            cands = self.containers(false);
        }
        let kind = if mutable && self.containers(true).is_empty() {
            ForEachKind::Ref
        } else {
            kind
        };
        let (c, elem) = self.rng.pick(&cands).clone();
        let iter = self.materialize(&c, kind == ForEachKind::Mut, 1);
        let name = self.fresh("x");
        let ty = match kind {
            ForEachKind::Copied => elem.clone(),
            k => Ty::Ref {
                inner: Box::new(elem.clone()),
                mutable: k == ForEachKind::Mut,
            },
        };
        self.hidden.push(c.root.clone());
        let body = self.in_loop(|g| {
            g.push_scope();
            g.declare(Var {
                name: name.clone(),
                ty,
                assignable: false,
                min_len: 0,
                bound: None,
            });
            let b = g.block(depth + 1);
            g.pop_scope();
            b
        });
        self.hidden.pop();
        st(StmtKind::ForEach {
            var: name,
            elem,
            kind,
            iter,
            body,
        })
    }

    fn arm_block(&mut self, depth: u32) -> Block {
        let saved = self.in_match;
        self.in_match = true;
        let b = self.block(depth + 1);
        self.in_match = saved;
        b
    }

    fn match_int(&mut self, depth: u32) -> Stmt {
        let t = self.int_ty();
        let scrutinee = if self.rng.chance(600) {
            self.int_nonlit(t, 1)
        } else {
            self.int_expr(t, 2)
        };
        let mut used: Vec<i128> = Vec::new();
        let n = self.rng.range(1, 3);
        let mut arms = Vec::new();
        for _ in 0..n {
            let mut pats = Vec::new();
            for _ in 0..self.rng.range(1, 2) {
                let v = if self.rng.chance(600) {
                    self.rng.range((-2i128).max(t.min()), 5)
                } else {
                    self.edge_value(t)
                };
                if !used.contains(&v) {
                    used.push(v);
                    pats.push(Pat::Int(v));
                }
            }
            if pats.is_empty() {
                continue;
            }
            let body = self.arm_block(depth);
            arms.push(Arm { pats, body });
        }
        let default = Some(self.arm_block(depth));
        st(StmtKind::Match {
            scrutinee,
            arms,
            default,
        })
    }

    fn match_enum(&mut self, depth: u32) -> Stmt {
        let enums = self.enum_names();
        let name = self.rng.pick(&enums).clone();
        let scrutinee = self.enum_expr(&name, 2);
        let variants = self.enum_variants(&name).unwrap_or_default();
        let mut arms = Vec::new();
        let mut covered = 0;
        let mut i = 0;
        while i < variants.len() {
            // Skip some variants so a default is needed.
            if self.rng.chance(250) {
                i += 1;
                continue;
            }
            let take = (self.rng.range(1, 2) as usize).min(variants.len() - i);
            let pats = variants[i..i + take]
                .iter()
                .map(|(v, _)| Pat::Variant {
                    enum_name: name.clone(),
                    variant: v.clone(),
                })
                .collect();
            covered += take;
            i += take;
            let body = self.arm_block(depth);
            arms.push(Arm { pats, body });
        }
        let default = if covered == variants.len() && self.rng.chance(800) {
            None
        } else if covered == variants.len() {
            // Every variant is covered: a default would be unreachable, so
            // the last arm is dropped and becomes the default instead.
            let last = arms.pop().map(|a| a.body).unwrap_or_default();
            Some(last)
        } else {
            Some(self.arm_block(depth))
        };
        st(StmtKind::Match {
            scrutinee,
            arms,
            default,
        })
    }

    // ---- Items. -------------------------------------------------------------

    fn consts(&mut self) {
        for _ in 0..self.rng.below(3) {
            let name = self.fresh("K");
            let (t, value) = if self.rng.chance(500) {
                (Int::Usize, lit(Int::Usize, self.rng.range(1, 4)))
            } else {
                let t = self.int_ty();
                (t, self.value_lit(t))
            };
            self.prog.consts.push(Const {
                name,
                ty: Ty::Int(t),
                value,
                pos: Pos::default(),
            });
        }
    }

    fn types(&mut self) {
        for _ in 0..self.rng.below(self.cfg.max_types as u64 + 1) {
            let name = self.fresh("E");
            let repr = self.int_ty();
            let n = self.rng.range(1, 4) as usize;
            let mut values: Vec<i128> = Vec::new();
            while values.len() < n {
                let v = if self.rng.chance(700) {
                    self.rng.range(0.max(repr.min()), 9)
                } else {
                    self.edge_value(repr)
                };
                if !values.contains(&v) {
                    values.push(v);
                }
            }
            let variants = values
                .into_iter()
                .enumerate()
                .map(|(i, v)| (format!("V{i}"), v))
                .collect();
            self.prog.types.push(TypeDef::Enum {
                name,
                repr,
                variants,
                pos: Pos::default(),
            });
        }
        for _ in 0..self.rng.below(self.cfg.max_types as u64 + 1) {
            let name = self.fresh("S");
            let n = self.rng.range(1, 3);
            let mut fields = Vec::new();
            for i in 0..n {
                let enums = self.enum_names();
                let structs = self.struct_names();
                let ty = match self.rng.weighted(&[
                    60,
                    10,
                    15,
                    if enums.is_empty() { 0 } else { 8 },
                    if structs.is_empty() { 0 } else { 7 },
                ]) {
                    0 => Ty::Int(self.int_ty()),
                    1 => Ty::Bool,
                    2 => {
                        let t = self.int_ty();
                        Ty::Array(Box::new(Ty::Int(t)), self.array_len())
                    }
                    3 => Ty::Named(self.rng.pick(&enums).clone()),
                    _ => Ty::Named(self.rng.pick(&structs).clone()),
                };
                fields.push(Field {
                    name: format!("m{i}"),
                    ty,
                });
            }
            self.prog.types.push(TypeDef::Struct {
                name,
                fields,
                methods: Vec::new(),
                drop: None,
                pos: Pos::default(),
            });
        }
    }

    fn param_ty(&mut self) -> (Ty, u64) {
        let structs = self.struct_names();
        let enums = self.enum_names();
        let has_s = !structs.is_empty();
        let target = |g: &mut Gen| -> Ty {
            if has_s && g.rng.chance(400) {
                Ty::Named(g.rng.pick(&structs).clone())
            } else {
                Ty::Int(g.int_ty())
            }
        };
        match self.rng.weighted(&[
            38,
            6,
            if has_s { 6 } else { 0 },
            if enums.is_empty() { 0 } else { 4 },
            4,
            12,
            12,
            10,
            8,
        ]) {
            0 => (Ty::Int(self.int_ty()), 0),
            1 => (Ty::Bool, 0),
            2 => (Ty::Named(self.rng.pick(&structs).clone()), 0),
            3 => (Ty::Named(self.rng.pick(&enums).clone()), 0),
            4 => (Ty::Option(Box::new(Ty::Int(self.int_ty()))), 0),
            5 => (
                Ty::Ref {
                    inner: Box::new(target(self)),
                    mutable: false,
                },
                0,
            ),
            6 => (
                Ty::Ref {
                    inner: Box::new(target(self)),
                    mutable: true,
                },
                0,
            ),
            k => {
                let elem = self.elem_ty();
                let min_len = self.rng.range(1, 3) as u64;
                (
                    Ty::Slice {
                        elem: Box::new(elem),
                        mutable: k == 8,
                    },
                    min_len,
                )
            }
        }
    }

    fn ret_ty(&mut self) -> Ty {
        let structs = self.struct_names();
        match self
            .rng
            .weighted(&[28, 45, 10, if structs.is_empty() { 0 } else { 10 }, 7])
        {
            0 => Ty::Unit,
            1 => Ty::Int(self.int_ty()),
            2 => Ty::Bool,
            3 => Ty::Named(self.rng.pick(&structs).clone()),
            _ => Ty::Option(Box::new(Ty::Int(self.int_ty()))),
        }
    }

    fn functions(&mut self) {
        let n = self.rng.range(1, self.cfg.max_fns as i128) as usize;
        for _ in 0..n {
            let name = self.fresh("f");
            let params = (0..self.rng.below(self.cfg.max_params as u64 + 1))
                .map(|_| {
                    let (ty, min_len) = self.param_ty();
                    (
                        Param {
                            name: self.fresh("p"),
                            ty,
                        },
                        min_len,
                    )
                })
                .collect();
            let ret = self.ret_ty();
            self.sigs.push(Sig { name, params, ret });
        }
        for i in 0..n {
            let f = self.function(i);
            self.prog.fns.push(f);
        }
        let main = self.main_fn();
        self.prog.fns.push(main);
    }

    fn start_body(&mut self, params: &[(Param, u64)], ret: Ty, callable: usize, is_main: bool) {
        self.scopes.clear();
        self.hidden.clear();
        self.pre.clear();
        self.loops = 0;
        self.in_match = false;
        self.ret = ret;
        self.is_main = is_main;
        self.callable = callable;
        self.push_scope();
        for (p, min_len) in params {
            self.declare(Var {
                name: p.name.clone(),
                ty: p.ty.clone(),
                assignable: !p.ty.is_view(),
                min_len: *min_len,
                bound: None,
            });
        }
    }

    fn function(&mut self, i: usize) -> Function {
        let sig = self.sigs[i].clone();
        self.start_body(&sig.params, sig.ret.clone(), i, false);
        let mut stmts = vec![st(StmtKind::Expr(builtin(
            Builtin::Println,
            vec![mk(ExprKind::Str(format!("{}:", sig.name)))],
        )))];
        // Show the parameters that can be shown.
        for (p, _) in &sig.params {
            let e = match &p.ty {
                Ty::Ref { inner, .. } => {
                    if self.rng.chance(500) {
                        let e = mk(ExprKind::Deref(Box::new(var(&p.name))));
                        stmts.extend(self.show(&p.name, e, &inner.clone()));
                    }
                    continue;
                }
                Ty::Slice { .. } => method(var(&p.name), Method::Len, vec![]),
                _ => var(&p.name),
            };
            let ty = match &p.ty {
                Ty::Slice { .. } => Ty::Int(Int::Usize),
                t => t.clone(),
            };
            if self.rng.chance(600) {
                stmts.extend(self.show(&p.name, e, &ty));
            }
        }
        let body = self.block(0);
        stmts.extend(body.stmts);
        if sig.ret != Ty::Unit && !ends_in_jump(&stmts) {
            let mut tail = Vec::new();
            let saved = std::mem::take(&mut self.pre);
            // Variables of the body's top block are out of scope now; the
            // return value is built from the parameters and constants.
            let r = self.return_stmt();
            tail.append(&mut self.pre);
            self.pre = saved;
            stmts.extend(tail);
            stmts.push(r);
        }
        self.pop_scope();
        Function {
            name: sig.name,
            generics: Vec::new(),
            receiver: None,
            params: sig.params.into_iter().map(|(p, _)| p).collect(),
            ret: sig.ret,
            body: Block { stmts },
            pos: Pos::default(),
        }
    }

    fn main_fn(&mut self) -> Function {
        let callable = self.sigs.len();
        self.start_body(&[], Ty::Int(Int::I32), callable, true);
        let mut stmts = Vec::new();
        // Interleave random statements with one call of every function.
        for i in 0..=callable {
            let n = self.rng.below(self.cfg.max_main_stmts as u64 / 2 + 1);
            for _ in 0..n {
                self.stmt_into(0, &mut stmts);
                if ends_in_jump(&stmts) {
                    break;
                }
            }
            if ends_in_jump(&stmts) {
                break;
            }
            if i < callable {
                let saved = std::mem::take(&mut self.pre);
                let c = self.call(i);
                let s = if self.sigs[i].ret == Ty::Unit {
                    vec![st(StmtKind::Expr(c))]
                } else {
                    let ty = self.sigs[i].ret.clone();
                    let name = self.fresh("r");
                    let mut v = vec![st(StmtKind::Let {
                        name: name.clone(),
                        ty: ty.clone(),
                        init: c,
                    })];
                    self.local(&name, ty.clone(), 0);
                    v.extend(self.show(&name, var(&name), &ty));
                    v
                };
                stmts.append(&mut self.pre);
                self.pre = saved;
                stmts.extend(s);
            }
        }
        if !ends_in_jump(&stmts) {
            let saved = std::mem::take(&mut self.pre);
            let r = self.return_stmt();
            stmts.append(&mut self.pre);
            self.pre = saved;
            stmts.push(r);
        }
        self.pop_scope();
        Function {
            name: "main".into(),
            generics: Vec::new(),
            receiver: None,
            params: Vec::new(),
            ret: Ty::Int(Int::I32),
            body: Block { stmts },
            pos: Pos::default(),
        }
    }
}

/// True when the last statement leaves the block for good.
fn ends_in_jump(stmts: &[Stmt]) -> bool {
    matches!(
        stmts.last().map(|s| &s.kind),
        Some(StmtKind::Return(_) | StmtKind::Break | StmtKind::Continue)
    )
}

// ---------------------------------------------------------------------------
// The property tests' bodies (docs/bijection.md §2). They live here, not in
// a test file, so that they are compiled with the library from the start;
// the test functions that call them are tests/pending/gen_laws.rs until the
// printers and importers exist.

/// The number of generated programs a property test checks:
/// `CHARYBDIS_PROP_CASES`, or `default` when it is unset or not a number.
pub fn prop_cases(default: u64) -> u64 {
    std::env::var("CHARYBDIS_PROP_CASES")
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(default)
}

/// The first line where the debug renderings of two trees differ, with
/// the lines before it.
pub fn tree_diff(want: &Program, got: &Program) -> String {
    let a = format!("{want:#?}");
    let b = format!("{got:#?}");
    let la: Vec<&str> = a.lines().collect();
    let lb: Vec<&str> = b.lines().collect();
    let first = la
        .iter()
        .zip(&lb)
        .position(|(x, y)| x != y)
        .unwrap_or(la.len().min(lb.len()));
    let mut out = format!(
        "trees differ at line {} of their debug rendering:\n",
        first + 1
    );
    for (i, l) in la
        .iter()
        .enumerate()
        .take(first)
        .skip(first.saturating_sub(4))
    {
        out.push_str(&format!("    {:>6} {l}\n", i + 1));
    }
    out.push_str(&format!(
        "  - {:>6} {}\n",
        first + 1,
        la.get(first).copied().unwrap_or("<end>")
    ));
    out.push_str(&format!(
        "  + {:>6} {}",
        first + 1,
        lb.get(first).copied().unwrap_or("<end>")
    ));
    out
}

fn findings_text(f: &[crate::Finding]) -> String {
    if f.is_empty() {
        return "  (no findings)\n".to_string();
    }
    f.iter().map(|d| format!("  {d}\n")).collect()
}

/// Law L1c on the program of `seed`: the subset's checker accepts it, and
/// `rust_parse(rust_print(p)) == p` and `cxx_import(cxx_print(p)) == p`.
/// The error names the seed, the failing step and the printed source.
pub fn law_l1(seed: u64) -> Result<(), String> {
    let p = program(seed);
    let findings = crate::check::check(&p, "generated");
    if !findings.is_empty() {
        return Err(format!(
            "seed {seed}: the checker rejects a generated program:\n{}",
            findings_text(&findings)
        ));
    }
    let rs = crate::rust_print::print(&p);
    // L4: no `unsafe` token, no `allow` beyond the prelude.
    if let Err(why) = crate::ledger::l4(&rs) {
        return Err(format!("seed {seed}: L4 fails ({why})\n--- Rust ---\n{rs}"));
    }
    match crate::rust_parse::parse(&rs, "generated.rs") {
        Ok(q) if q == p => {}
        Ok(q) => {
            return Err(format!(
                "seed {seed}: rust_parse(rust_print(p)) != p\n{}\n--- Rust ---\n{rs}",
                tree_diff(&p, &q)
            ))
        }
        Err(f) => {
            return Err(format!(
                "seed {seed}: rust_parse rejects rust_print(p):\n{}--- Rust ---\n{rs}",
                findings_text(&f)
            ))
        }
    }
    let cx = crate::cxx_print::print(&p);
    match crate::cxx_import::import_source(&cx, &format!("generated_{seed}.cpp")) {
        Ok(q) if q == p => Ok(()),
        Ok(q) => Err(format!(
            "seed {seed}: cxx_import(cxx_print(p)) != p\n{}\n--- C++ ---\n{cx}",
            tree_diff(&p, &q)
        )),
        Err(f) => Err(format!(
            "seed {seed}: cxx_import rejects cxx_print(p):\n{}--- C++ ---\n{cx}",
            findings_text(&f)
        )),
    }
}

/// Law L2 on the program of `seed`: `cxx_print(p)` built with clang++ and
/// `rust_print(p)` built with rustc (see [`crate::harness`]) print the same
/// bytes and end the same way. The sources and executables are left in
/// `dir/cxx` and `dir/rust`. Returns the C++ side's outcome, so that a
/// caller can count how the programs ended.
pub fn law_l2(seed: u64, dir: &std::path::Path) -> Result<crate::harness::Outcome, String> {
    use crate::harness;
    let p = program(seed);
    let cx = crate::cxx_print::print(&p);
    let rs = crate::rust_print::print(&p);
    let ce = harness::build_cxx(&cx, &dir.join("cxx"))
        .map_err(|e| format!("seed {seed}: the C++ side does not build: {e}"))?;
    let re = harness::build_rust(&rs, &dir.join("rust"))
        .map_err(|e| format!("seed {seed}: the Rust side does not build: {e}"))?;
    let limit = std::time::Duration::from_secs(10);
    let a = harness::run(&ce, &[], limit);
    let b = harness::run(&re, &[], limit);
    harness::compare(&a, &b).map_err(|e| {
        format!(
            "seed {seed}: C++ (left) and Rust (right) differ:\n{e}\nsources in {}",
            dir.display()
        )
    })?;
    Ok(a)
}
