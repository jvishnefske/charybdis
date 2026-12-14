//! Properties of the program generator that hold without the printers:
//! determinism, variety (every construct of S0 appears), and the
//! structural rules of the subset, checked by a small independent type
//! and scope checker written for this test.

use charybdis_cxx::core::{
    mutated_locals, BinOp, Block, Builtin, CastKind, Expr, ExprKind, ForEachKind, Function, Int,
    Len, Method, Pat, Program, Stmt, StmtKind, Ty, TypeDef, UnOp,
};
use charybdis_cxx::gen::{self, Config, Rng};
use std::collections::{BTreeMap, BTreeSet};

const SEEDS: u64 = 500;

#[test]
fn the_same_seed_gives_the_same_program() {
    for seed in [0, 1, 2, 17, 12345, u64::MAX] {
        assert_eq!(gen::program(seed), gen::program(seed), "seed {seed}");
    }
    let distinct: BTreeSet<String> = (0..50).map(|s| format!("{:?}", gen::program(s))).collect();
    assert!(distinct.len() >= 49, "only {} distinct", distinct.len());
}

#[test]
fn the_random_numbers_are_fixed_forever() {
    // splitmix64 from seed 0: a changed sequence would silently change
    // every generated program, and with it every recorded failing seed.
    let mut r = Rng::new(0);
    assert_eq!(r.next_u64(), 0xE220_A839_7B1D_CDAF);
    assert_eq!(r.next_u64(), 0x6E78_9E6A_A1B9_65F4);
    let mut r = Rng::new(7);
    for _ in 0..1000 {
        let v = r.range(-3, 5);
        assert!((-3..=5).contains(&v));
        assert!(r.below(3) < 3);
    }
    assert_eq!(r.below(0), 0);
    assert_eq!(r.range(4, 4), 4);
}

#[test]
fn every_program_is_well_typed_and_inside_the_subset() {
    for seed in 0..SEEDS {
        let p = gen::program(seed);
        if let Err(e) = Checker::new(&p).program() {
            panic!("seed {seed}: {e}\n{p:#?}");
        }
    }
}

#[test]
fn a_calm_configuration_has_no_raw_hazards() {
    // With no risk at all, no explicit abort and no unguarded unwrap
    // appear.
    let cfg = Config {
        risky_per_mille: 0,
        ..Config::default()
    };
    for seed in 0..200 {
        let p = gen::program_with(seed, &cfg);
        Checker::new(&p).program().unwrap();
        let mut c = Census::default();
        c.program(&p);
        assert_eq!(c.count("builtin Abort"), 0, "seed {seed}");
    }
}

#[test]
fn over_many_seeds_every_construct_appears() {
    let mut c = Census::default();
    for seed in 0..SEEDS {
        c.program(&gen::program(seed));
    }
    let mut want: Vec<String> = [
        "stmt Let",
        "stmt Assign",
        "stmt Assign deref",
        "stmt Expr",
        "stmt If",
        "stmt If else",
        "stmt If else-if",
        "stmt While",
        "stmt Loop",
        "stmt ForRange",
        "stmt ForRange len",
        "stmt ForEach Ref",
        "stmt ForEach Copied",
        "stmt ForEach Mut",
        "stmt Match int",
        "stmt Match enum",
        "stmt Match enum exhaustive",
        "stmt Break",
        "stmt Continue",
        "stmt Return value",
        "stmt Return unit",
        "stmt Return early",
        "stmt Block",
        "loop inside match arm",
        "expr Bool",
        "expr Str",
        "expr Str escaped",
        "expr Var",
        "expr Call",
        "expr Deref",
        "expr Field",
        "expr Index",
        "expr Index out of range literal",
        "expr Borrow shared",
        "expr Borrow mut",
        "expr StructLit",
        "expr ArrayLit",
        "expr ArrayRepeat",
        "expr ArrayRepeat const len",
        "expr VecLit",
        "expr VecLit empty",
        "expr VecRepeat",
        "expr None",
        "expr Some",
        "expr Variant",
        "expr Cond",
        "builtin Print",
        "builtin Println",
        "builtin Abort",
        "param value",
        "param Ref",
        "param Ref mut",
        "param Slice",
        "param Slice mut",
        "ret unit",
        "ret int",
        "ret bool",
        "ret struct",
        "ret option",
        "const",
        "enum",
        "struct",
        "struct field struct",
        "struct field array",
        "struct field enum",
        "cast from bool",
        "cast from enum",
        "unwrap guarded",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for t in Int::ALL {
        want.push(format!("lit {}", t.rust()));
        want.push(format!("lit {} min", t.rust()));
        want.push(format!("lit {} max", t.rust()));
        for k in ["As", "Checked"] {
            want.push(format!("cast {k} to {}", t.rust()));
        }
        want.push(format!("let {}", t.rust()));
    }
    for op in [
        "Add", "Sub", "Mul", "Div", "Rem", "BitAnd", "BitOr", "BitXor", "Shl", "Shr", "Eq", "Ne",
        "Lt", "Le", "Gt", "Ge", "And", "Or",
    ] {
        want.push(format!("binop {op}"));
    }
    for op in ["Neg", "BitNot", "Not"] {
        want.push(format!("unop {op}"));
    }
    for m in [
        "WrappingAdd",
        "WrappingSub",
        "WrappingMul",
        "WrappingNeg",
        "Len",
        "IsEmpty",
        "Push",
        "IsSome",
        "Unwrap",
        "UnwrapOr",
    ] {
        want.push(format!("method {m}"));
    }
    let missing: Vec<&String> = want.iter().filter(|w| c.count(w) == 0).collect();
    if std::env::var_os("CHARYBDIS_GEN_CENSUS").is_some() {
        eprintln!("{:#?}", c.0);
    }
    assert!(
        missing.is_empty(),
        "never generated: {missing:?}\n{:#?}",
        c.0
    );
}

#[test]
fn programs_have_a_useful_size() {
    let mut sizes = Vec::new();
    for seed in 0..SEEDS {
        let mut c = Census::default();
        c.program(&gen::program(seed));
        sizes.push(c.count("stmt"));
    }
    sizes.sort();
    let median = sizes[sizes.len() / 2];
    assert!(
        (15..=400).contains(&median),
        "median statement count {median}"
    );
    assert!(
        *sizes.last().unwrap() < 3000,
        "largest {}",
        sizes.last().unwrap()
    );
}

// ---------------------------------------------------------------------------
// A census of constructs.

#[derive(Default)]
struct Census(BTreeMap<String, usize>);

impl Census {
    fn add(&mut self, k: impl Into<String>) {
        *self.0.entry(k.into()).or_default() += 1;
    }

    fn count(&self, k: &str) -> usize {
        self.0.get(k).copied().unwrap_or(0)
    }

    fn program(&mut self, p: &Program) {
        for _ in &p.consts {
            self.add("const");
        }
        for t in &p.types {
            match t {
                TypeDef::Enum { .. } => self.add("enum"),
                TypeDef::Struct { fields, .. } => {
                    self.add("struct");
                    for f in fields {
                        match &f.ty {
                            Ty::Named(n) => match p.type_def(n) {
                                Some(TypeDef::Struct { .. }) => self.add("struct field struct"),
                                _ => self.add("struct field enum"),
                            },
                            Ty::Array(..) => self.add("struct field array"),
                            _ => {}
                        }
                    }
                }
                TypeDef::Sum { .. } => self.add("sum"),
            }
        }
        for f in &p.fns {
            for q in &f.params {
                match &q.ty {
                    Ty::Ref { mutable: false, .. } => self.add("param Ref"),
                    Ty::Ref { mutable: true, .. } => self.add("param Ref mut"),
                    Ty::Slice { mutable: false, .. } => self.add("param Slice"),
                    Ty::Slice { mutable: true, .. } => self.add("param Slice mut"),
                    _ => self.add("param value"),
                }
            }
            if f.name != "main" {
                self.add(match &f.ret {
                    Ty::Unit => "ret unit",
                    Ty::Int(_) => "ret int",
                    Ty::Bool => "ret bool",
                    Ty::Named(_) => "ret struct",
                    Ty::Option(_) => "ret option",
                    _ => "ret other",
                });
            }
            self.block(&f.body, false, true);
        }
    }

    fn block(&mut self, b: &Block, in_match: bool, top: bool) {
        for (i, s) in b.stmts.iter().enumerate() {
            let last_of_fn = top && i + 1 == b.stmts.len();
            self.stmt(s, in_match, last_of_fn);
        }
    }

    fn stmt(&mut self, s: &Stmt, in_match: bool, last_of_fn: bool) {
        self.add("stmt");
        match &s.kind {
            StmtKind::Let { ty, init, .. } => {
                self.add("stmt Let");
                if let Ty::Int(t) = ty {
                    self.add(format!("let {}", t.rust()));
                }
                self.expr(init);
            }
            StmtKind::Assign { place, value } => {
                self.add("stmt Assign");
                if matches!(place.kind, ExprKind::Deref(_)) {
                    self.add("stmt Assign deref");
                }
                self.expr(place);
                self.expr(value);
            }
            StmtKind::Expr(e) => {
                self.add("stmt Expr");
                self.expr(e);
            }
            StmtKind::If { cond, then, els } => {
                self.add("stmt If");
                self.expr(cond);
                self.block(then, in_match, false);
                if let Some(e) = els {
                    if e.stmts.len() == 1 && matches!(e.stmts[0].kind, StmtKind::If { .. }) {
                        self.add("stmt If else-if");
                    } else {
                        self.add("stmt If else");
                    }
                    self.block(e, in_match, false);
                }
            }
            StmtKind::While { cond, body } => {
                self.add("stmt While");
                if in_match {
                    self.add("loop inside match arm");
                }
                self.expr(cond);
                self.block(body, false, false);
            }
            StmtKind::Loop { body } => {
                self.add("stmt Loop");
                if in_match {
                    self.add("loop inside match arm");
                }
                self.block(body, false, false);
            }
            StmtKind::ForRange {
                start, end, body, ..
            } => {
                self.add("stmt ForRange");
                if in_match {
                    self.add("loop inside match arm");
                }
                if matches!(end.kind, ExprKind::Method { m: Method::Len, .. }) {
                    self.add("stmt ForRange len");
                }
                self.expr(start);
                self.expr(end);
                self.block(body, false, false);
            }
            StmtKind::ForEach {
                kind, iter, body, ..
            } => {
                self.add(format!("stmt ForEach {kind:?}"));
                if in_match {
                    self.add("loop inside match arm");
                }
                self.expr(iter);
                self.block(body, false, false);
            }
            StmtKind::Match {
                scrutinee,
                arms,
                default,
            } => {
                let is_enum = arms
                    .iter()
                    .any(|a| a.pats.iter().any(|p| matches!(p, Pat::Variant { .. })));
                if is_enum {
                    self.add("stmt Match enum");
                    if default.is_none() {
                        self.add("stmt Match enum exhaustive");
                    }
                } else {
                    self.add("stmt Match int");
                }
                self.expr(scrutinee);
                for a in arms {
                    self.block(&a.body, true, false);
                }
                if let Some(d) = default {
                    self.block(d, true, false);
                }
            }
            StmtKind::Break => self.add("stmt Break"),
            StmtKind::Continue => self.add("stmt Continue"),
            StmtKind::Return(e) => {
                if !last_of_fn {
                    self.add("stmt Return early");
                }
                match e {
                    Some(e) => {
                        self.add("stmt Return value");
                        self.expr(e);
                    }
                    None => self.add("stmt Return unit"),
                }
            }
            StmtKind::Block(b) => {
                self.add("stmt Block");
                self.block(b, in_match, false);
            }
            StmtKind::MatchSum { .. } => self.add("stmt MatchSum"),
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Int { value, ty } => {
                self.add(format!("lit {}", ty.rust()));
                if *value == Int::min(*ty) {
                    self.add(format!("lit {} min", ty.rust()));
                }
                if *value == Int::max(*ty) {
                    self.add(format!("lit {} max", ty.rust()));
                }
            }
            ExprKind::Bool(_) => self.add("expr Bool"),
            ExprKind::Str(s) => {
                self.add("expr Str");
                if s.contains(['\t', '"', '\\']) {
                    self.add("expr Str escaped");
                }
            }
            ExprKind::Var(_) => self.add("expr Var"),
            ExprKind::Unary { op, e } => {
                self.add(format!("unop {op:?}"));
                self.expr(e);
            }
            ExprKind::Binary { op, l, r } => {
                self.add(format!("binop {op:?}"));
                self.expr(l);
                self.expr(r);
            }
            ExprKind::Cast { kind, ty, e } => {
                self.add(format!("cast {kind:?} to {}", ty.rust()));
                match &e.kind {
                    ExprKind::Bool(_) | ExprKind::Unary { op: UnOp::Not, .. } => {
                        self.add("cast from bool")
                    }
                    ExprKind::Binary { op, .. } if !op.is_helper() => self.add("cast from bool"),
                    ExprKind::Variant { .. } => self.add("cast from enum"),
                    _ => {}
                }
                self.expr(e);
            }
            ExprKind::Call { args, .. } => {
                self.add("expr Call");
                args.iter().for_each(|a| self.expr(a));
            }
            ExprKind::Builtin { f, args } => {
                self.add(format!("builtin {f:?}"));
                args.iter().for_each(|a| self.expr(a));
            }
            ExprKind::Method { recv, m, args } => {
                self.add(format!("method {m:?}"));
                self.expr(recv);
                args.iter().for_each(|a| self.expr(a));
            }
            ExprKind::Borrow { mutable, e } => {
                self.add(if *mutable {
                    "expr Borrow mut"
                } else {
                    "expr Borrow shared"
                });
                self.expr(e);
            }
            ExprKind::Deref(e) => {
                self.add("expr Deref");
                self.expr(e);
            }
            ExprKind::Field { e, .. } => {
                self.add("expr Field");
                self.expr(e);
            }
            ExprKind::Index { e, idx } => {
                self.add("expr Index");
                if matches!(idx.kind, ExprKind::Int { .. }) {
                    // Literal indices at or past the container's static
                    // length come only from risky programs; counted
                    // roughly by size (no container is longer than 4
                    // statically).
                    if let ExprKind::Int { value, .. } = idx.kind {
                        if value >= 4 {
                            self.add("expr Index out of range literal");
                        }
                    }
                }
                self.expr(e);
                self.expr(idx);
            }
            ExprKind::StructLit { fields, .. } => {
                self.add("expr StructLit");
                fields.iter().for_each(|(_, v)| self.expr(v));
            }
            ExprKind::ArrayLit { elems, .. } => {
                self.add("expr ArrayLit");
                elems.iter().for_each(|v| self.expr(v));
            }
            ExprKind::ArrayRepeat { value, len, .. } => {
                self.add("expr ArrayRepeat");
                if matches!(len, Len::Const(_)) {
                    self.add("expr ArrayRepeat const len");
                }
                self.expr(value);
            }
            ExprKind::VecLit { elems, .. } => {
                self.add("expr VecLit");
                if elems.is_empty() {
                    self.add("expr VecLit empty");
                }
                elems.iter().for_each(|v| self.expr(v));
            }
            ExprKind::VecRepeat { value, count, .. } => {
                self.add("expr VecRepeat");
                self.expr(value);
                self.expr(count);
            }
            ExprKind::None_(_) => self.add("expr None"),
            ExprKind::Some_(e) => {
                self.add("expr Some");
                self.expr(e);
            }
            ExprKind::Variant { .. } => self.add("expr Variant"),
            ExprKind::Cond { c, t, f } => {
                self.add("expr Cond");
                if let (
                    ExprKind::Method {
                        m: Method::IsSome, ..
                    },
                    ExprKind::Method {
                        m: Method::Unwrap, ..
                    },
                ) = (&c.kind, &t.kind)
                {
                    self.add("unwrap guarded");
                }
                self.expr(c);
                self.expr(t);
                self.expr(f);
            }
            other => self.add(format!("expr other {other:?}")),
        }
    }
}

// ---------------------------------------------------------------------------
// An independent checker of the rules the generator promises.

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Const,
    Param,
    Local,
    /// A `for` variable: never assigned, never `mut`.
    LoopVar,
}

struct Checker<'a> {
    p: &'a Program,
    scopes: Vec<Vec<(String, Ty, Kind)>>,
    ret: Ty,
    /// Loops around the current statement, and whether a `match` arm lies
    /// between the innermost loop and here.
    loops: u32,
    in_match: bool,
    fn_index: usize,
    loop_vars: BTreeSet<String>,
    /// `i32` range variables: Rust infers their type from the literal
    /// bounds, too late for method resolution.
    inferred: BTreeSet<String>,
}

type R<T> = Result<T, String>;

fn ensure(ok: bool, msg: impl FnOnce() -> String) -> R<()> {
    if ok {
        Ok(())
    } else {
        Err(msg())
    }
}

/// True when `e` holds a call with an effect anywhere (a program call, a
/// print or abort, a mutating method).
fn has_effect(e: &Expr) -> bool {
    let mut found = false;
    visit(e, &mut |x| {
        if matches!(
            x.kind,
            ExprKind::Call { .. }
                | ExprKind::Builtin { .. }
                | ExprKind::Method {
                    m: Method::Push | Method::PopBack | Method::Clear | Method::PushStr,
                    ..
                }
        ) {
            found = true;
        }
    });
    found
}

fn mentions(e: &Expr, name: &str) -> bool {
    let mut found = false;
    visit(e, &mut |x| {
        if matches!(&x.kind, ExprKind::Var(n) if n == name) {
            found = true;
        }
    });
    found
}

fn visit(e: &Expr, f: &mut impl FnMut(&Expr)) {
    f(e);
    match &e.kind {
        ExprKind::Unary { e, .. }
        | ExprKind::Cast { e, .. }
        | ExprKind::Borrow { e, .. }
        | ExprKind::Deref(e)
        | ExprKind::Field { e, .. }
        | ExprKind::Clone(e)
        | ExprKind::Some_(e) => visit(e, f),
        ExprKind::Binary { l, r, .. } => {
            visit(l, f);
            visit(r, f);
        }
        ExprKind::Call { args, .. } | ExprKind::Builtin { args, .. } => {
            args.iter().for_each(|a| visit(a, f))
        }
        ExprKind::Method { recv, args, .. } => {
            visit(recv, f);
            args.iter().for_each(|a| visit(a, f));
        }
        ExprKind::Index { e, idx } => {
            visit(e, f);
            visit(idx, f);
        }
        ExprKind::StructLit { fields, .. } => fields.iter().for_each(|(_, v)| visit(v, f)),
        ExprKind::ArrayLit { elems, .. } | ExprKind::VecLit { elems, .. } => {
            elems.iter().for_each(|v| visit(v, f))
        }
        ExprKind::ArrayRepeat { value, .. } => visit(value, f),
        ExprKind::VecRepeat { value, count, .. } => {
            visit(value, f);
            visit(count, f);
        }
        ExprKind::Cond { c, t, f: g } => {
            visit(c, f);
            visit(t, f);
            visit(g, f);
        }
        _ => {}
    }
}

fn root(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Var(n) => Some(n),
        ExprKind::Field { e, .. }
        | ExprKind::Index { e, .. }
        | ExprKind::Deref(e)
        | ExprKind::Borrow { e, .. } => root(e),
        _ => None,
    }
}

impl<'a> Checker<'a> {
    fn new(p: &'a Program) -> Self {
        Checker {
            p,
            scopes: Vec::new(),
            ret: Ty::Unit,
            loops: 0,
            in_match: false,
            fn_index: 0,
            loop_vars: BTreeSet::new(),
            inferred: BTreeSet::new(),
        }
    }

    fn lookup(&self, n: &str) -> R<(Ty, Kind)> {
        for s in self.scopes.iter().rev() {
            if let Some((_, t, k)) = s.iter().rev().find(|(m, _, _)| m == n) {
                return Ok((t.clone(), k.clone()));
            }
        }
        if let Some(c) = self.p.consts.iter().find(|c| c.name == n) {
            return Ok((c.ty.clone(), Kind::Const));
        }
        Err(format!("`{n}` is not in scope"))
    }

    fn declare(&mut self, n: &str, ty: Ty, k: Kind) -> R<()> {
        ensure(charybdis_cxx::core::valid_ident(n), || {
            format!("`{n}` is not an identifier of the subset")
        })?;
        // The generator never shadows: every name is fresh.
        ensure(self.lookup(n).is_err(), || format!("`{n}` shadows"))?;
        if let Some(s) = self.scopes.last_mut() {
            s.push((n.to_string(), ty, k));
        }
        Ok(())
    }

    fn len_of(&self, l: &Len) -> R<u64> {
        match l {
            Len::Lit(n) => Ok(*n),
            Len::Const(c) => match self.p.consts.iter().find(|k| &k.name == c) {
                Some(k) => match (&k.ty, &k.value.kind) {
                    (Ty::Int(Int::Usize), ExprKind::Int { value, .. }) => Ok(*value as u64),
                    _ => Err(format!("length constant `{c}` is not a usize literal")),
                },
                None => Err(format!("no constant `{c}`")),
            },
        }
    }

    /// Types are equal, array lengths compared by value.
    fn same(&self, a: &Ty, b: &Ty) -> bool {
        match (a, b) {
            (Ty::Array(x, l), Ty::Array(y, m)) => {
                self.same(x, y) && self.len_of(l).ok() == self.len_of(m).ok()
            }
            (Ty::Option(x), Ty::Option(y)) | (Ty::Vec(x), Ty::Vec(y)) => self.same(x, y),
            _ => a == b,
        }
    }

    fn expect(&self, got: &Ty, want: &Ty, what: &str) -> R<()> {
        ensure(self.same(got, want), || {
            format!("{what}: expected {want:?}, found {got:?}")
        })
    }

    fn struct_fields(&self, n: &str) -> Option<&'a Vec<charybdis_cxx::core::Field>> {
        match self.p.type_def(n) {
            Some(TypeDef::Struct { fields, .. }) => Some(fields),
            _ => None,
        }
    }

    fn is_enum(&self, t: &Ty) -> bool {
        matches!(t, Ty::Named(n) if matches!(self.p.type_def(n), Some(TypeDef::Enum { .. })))
    }

    fn program(&mut self) -> R<()> {
        let p = self.p;
        let mut names = BTreeSet::new();
        for c in &p.consts {
            ensure(names.insert(c.name.clone()), || format!("{} twice", c.name))?;
            let t = self.ty_of(&c.value)?;
            self.expect(&t, &c.ty, &c.name)?;
            ensure(matches!(c.value.kind, ExprKind::Int { .. }), || {
                format!("constant {} is not a literal", c.name)
            })?;
        }
        for t in &p.types {
            ensure(names.insert(t.name().to_string()), || {
                format!("{} twice", t.name())
            })?;
            match t {
                TypeDef::Enum { repr, variants, .. } => {
                    ensure(!variants.is_empty(), || "an empty enum".into())?;
                    let vals: BTreeSet<i128> = variants.iter().map(|(_, v)| *v).collect();
                    ensure(vals.len() == variants.len(), || {
                        "duplicate discriminant".into()
                    })?;
                    ensure(vals.iter().all(|v| repr.contains(*v)), || {
                        "discriminant out of range".into()
                    })?;
                }
                TypeDef::Struct {
                    name,
                    fields,
                    methods,
                    drop,
                    ..
                } => {
                    ensure(methods.is_empty() && drop.is_none(), || {
                        format!("{name} has S1 members")
                    })?;
                    for f in fields {
                        ensure(!f.ty.is_view(), || format!("{name}.{} is a view", f.name))?;
                        // Fields only name types defined before.
                        if let Ty::Named(n) = &f.ty {
                            ensure(names.contains(n), || format!("{name}.{} uses {n}", f.name))?;
                        }
                    }
                }
                TypeDef::Sum { .. } => return Err("a sum type is S1".into()),
            }
        }
        let main = p.fns.last().ok_or("no functions")?;
        ensure(
            main.name == "main" && main.params.is_empty() && main.ret == Ty::Int(Int::I32),
            || "the last function is not `int main()`".into(),
        )?;
        for (i, f) in p.fns.iter().enumerate() {
            ensure(names.insert(f.name.clone()), || format!("{} twice", f.name))?;
            self.fn_index = i;
            self.function(f)
                .map_err(|e| format!("in function {}: {e}", f.name))?;
        }
        Ok(())
    }

    fn function(&mut self, f: &Function) -> R<()> {
        ensure(f.generics.is_empty() && f.receiver.is_none(), || {
            "S1 function".into()
        })?;
        self.scopes = vec![Vec::new()];
        self.ret = f.ret.clone();
        self.loops = 0;
        self.in_match = false;
        self.loop_vars.clear();
        for q in &f.params {
            if let Ty::Ref { inner, .. } = &q.ty {
                ensure(!inner.is_view(), || "a reference to a view".into())?;
            }
            self.declare(&q.name, q.ty.clone(), Kind::Param)?;
        }
        self.block(&f.body)?;
        if f.ret != Ty::Unit {
            // Returns on every path: the body ends with `return`.
            ensure(
                matches!(
                    f.body.stmts.last().map(|s| &s.kind),
                    Some(StmtKind::Return(Some(_)))
                ),
                || "a non-unit function does not end with return".into(),
            )?;
        }
        if f.name == "main" {
            if let Some(StmtKind::Return(Some(e))) = f.body.stmts.last().map(|s| &s.kind) {
                self.exit_code(e)?;
            }
        }
        // Loop variables are never mutable (C++ writes them `const`).
        let m = mutated_locals(self.p, f);
        for v in &self.loop_vars {
            ensure(!m.contains(v), || format!("loop variable {v} is mutated"))?;
        }
        for c in &self.p.consts {
            ensure(!m.contains(&c.name), || {
                format!("constant {} is mutated", c.name)
            })?;
        }
        Ok(())
    }

    /// `main`'s exit code is in `0..=100` by construction.
    fn exit_code(&self, e: &Expr) -> R<()> {
        match &e.kind {
            ExprKind::Int { value, .. } => {
                ensure((0..=100).contains(value), || format!("exit code {value}"))
            }
            ExprKind::Cast {
                kind: CastKind::As,
                ty: Int::I32,
                e,
            } => match &e.kind {
                ExprKind::Binary {
                    op: BinOp::Rem, r, ..
                } if matches!(
                    r.kind,
                    ExprKind::Int {
                        value: 101,
                        ty: Int::U8
                    }
                ) =>
                {
                    Ok(())
                }
                _ => Err("exit code not folded into 0..=100".into()),
            },
            _ => Err("exit code not folded into 0..=100".into()),
        }
    }

    fn block(&mut self, b: &Block) -> R<()> {
        self.scopes.push(Vec::new());
        for (i, s) in b.stmts.iter().enumerate() {
            let is_jump = matches!(
                s.kind,
                StmtKind::Return(_) | StmtKind::Break | StmtKind::Continue
            );
            ensure(!is_jump || i + 1 == b.stmts.len(), || {
                "a jump is not the last statement of its block".into()
            })?;
            self.stmt(s)?;
        }
        self.scopes.pop();
        Ok(())
    }

    fn in_loop(&mut self, f: impl FnOnce(&mut Self) -> R<()>) -> R<()> {
        let saved = self.in_match;
        self.in_match = false;
        self.loops += 1;
        let r = f(self);
        self.loops -= 1;
        self.in_match = saved;
        r
    }

    /// The expression of a statement position: a call or other effect is
    /// allowed at the top, but nowhere inside (§6.4, as the generator
    /// promises it).
    fn top_expr(&mut self, e: &Expr) -> R<Ty> {
        match &e.kind {
            ExprKind::Call { args, .. } | ExprKind::Builtin { args, .. } => {
                for a in args {
                    ensure(!has_effect(a), || "an effect inside an argument".into())?;
                }
            }
            ExprKind::Method { recv, args, .. } => {
                ensure(!has_effect(recv), || "an effect in a receiver".into())?;
                for a in args {
                    ensure(!has_effect(a), || "an effect inside an argument".into())?;
                }
            }
            _ => ensure(!has_effect(e), || "an effect inside an expression".into())?,
        }
        self.ty_of(e)
    }

    fn stmt(&mut self, s: &Stmt) -> R<()> {
        match &s.kind {
            StmtKind::Let { name, ty, init } => {
                ensure(!ty.is_view(), || format!("local {name} is a view"))?;
                let t = self.top_expr(init)?;
                self.expect(&t, ty, &format!("let {name}"))?;
                self.declare(name, ty.clone(), Kind::Local)
            }
            StmtKind::Assign { place, value } => {
                self.assignable(place)?;
                let pt = self.ty_of(place)?;
                let vt = self.top_expr(value)?;
                self.expect(&vt, &pt, "assignment")
            }
            StmtKind::Expr(e) => {
                ensure(
                    matches!(
                        e.kind,
                        ExprKind::Call { .. } | ExprKind::Builtin { .. } | ExprKind::Method { .. }
                    ),
                    || "an expression statement that is not a call".into(),
                )?;
                self.top_expr(e).map(|_| ())
            }
            StmtKind::If { cond, then, els } => {
                let t = self.top_expr(cond)?;
                self.expect(&t, &Ty::Bool, "if condition")?;
                self.block(then)?;
                if let Some(b) = els {
                    self.block(b)?;
                }
                Ok(())
            }
            StmtKind::While { cond, body } => {
                let t = self.top_expr(cond)?;
                self.expect(&t, &Ty::Bool, "while condition")?;
                // The counter discipline: the body starts with `k = k + 1`
                // for the counter the condition compares to a small bound.
                self.bounded_counter(cond, body, 0)?;
                self.in_loop(|c| c.block(body))
            }
            StmtKind::Loop { body } => {
                ensure(body.stmts.len() >= 2, || "an unbounded loop".into())?;
                match &body.stmts[0].kind {
                    StmtKind::If {
                        cond,
                        then,
                        els: None,
                    } if matches!(then.stmts.as_slice(), [s] if matches!(s.kind, StmtKind::Break)) => {
                        self.bounded_counter(cond, body, 1)?
                    }
                    _ => return Err("a loop without its exit test first".into()),
                }
                self.in_loop(|c| c.block(body))
            }
            StmtKind::ForRange {
                var,
                ty,
                start,
                end,
                body,
            } => {
                let a = self.top_expr(start)?;
                let b = self.top_expr(end)?;
                self.expect(&a, &Ty::Int(*ty), "range start")?;
                self.expect(&b, &Ty::Int(*ty), "range end")?;
                match (&start.kind, &end.kind) {
                    (ExprKind::Int { value: x, .. }, ExprKind::Int { value: y, .. }) => {
                        ensure((y - x).abs() <= 6 && x.abs() <= 6, || {
                            format!("range {x}..{y} is not small")
                        })?
                    }
                    (ExprKind::Int { value: 0, .. }, ExprKind::Method { m: Method::Len, .. }) => {}
                    _ => return Err("range bounds are not literals or 0..len".into()),
                }
                self.in_loop(|c| {
                    c.scopes.push(Vec::new());
                    c.declare(var, Ty::Int(*ty), Kind::LoopVar)?;
                    c.loop_vars.insert(var.clone());
                    if *ty == Int::I32 {
                        c.inferred.insert(var.clone());
                    }
                    let r = c.block(body);
                    c.scopes.pop();
                    r
                })
            }
            StmtKind::ForEach {
                var,
                elem,
                kind,
                iter,
                body,
            } => {
                let it = self.top_expr(iter)?;
                let e = match &it {
                    Ty::Array(e, _) | Ty::Vec(e) | Ty::Slice { elem: e, .. } => (**e).clone(),
                    other => return Err(format!("for over {other:?}")),
                };
                self.expect(&e, elem, "for element")?;
                if *kind == ForEachKind::Mut {
                    match &it {
                        Ty::Slice { mutable, .. } => {
                            ensure(*mutable, || "iter_mut over &[T]".into())?
                        }
                        _ => self.assignable(iter)?,
                    }
                }
                // The body never mentions the container's root.
                let r = root(iter).ok_or("for over a non-place")?.to_string();
                ensure(!body_mentions(body, &r), || {
                    format!("the body of a for over {r} mentions it")
                })?;
                let ty = match kind {
                    ForEachKind::Copied => elem.clone(),
                    k => Ty::Ref {
                        inner: Box::new(elem.clone()),
                        mutable: *k == ForEachKind::Mut,
                    },
                };
                self.in_loop(|c| {
                    c.scopes.push(Vec::new());
                    c.declare(var, ty, Kind::LoopVar)?;
                    c.loop_vars.insert(var.clone());
                    let r = c.block(body);
                    c.scopes.pop();
                    r
                })
            }
            StmtKind::Match {
                scrutinee,
                arms,
                default,
            } => {
                let t = self.top_expr(scrutinee)?;
                let mut seen: Vec<Pat> = Vec::new();
                for a in arms {
                    ensure(!a.pats.is_empty(), || "an arm without patterns".into())?;
                    for p in &a.pats {
                        match (p, &t) {
                            (Pat::Int(v), Ty::Int(i)) => {
                                ensure(i.contains(*v), || format!("pattern {v} out of range"))?
                            }
                            (Pat::Variant { enum_name, variant }, Ty::Named(n)) => {
                                ensure(enum_name == n, || "pattern of another enum".into())?;
                                let ok = matches!(self.p.type_def(n),
                                    Some(TypeDef::Enum { variants, .. })
                                        if variants.iter().any(|(v, _)| v == variant));
                                ensure(ok, || format!("no variant {n}::{variant}"))?;
                            }
                            _ => return Err(format!("pattern {p:?} on {t:?}")),
                        }
                        ensure(!seen.contains(p), || format!("pattern {p:?} twice"))?;
                        seen.push(p.clone());
                    }
                }
                match (&t, default) {
                    (Ty::Int(_), None) => {
                        return Err("a match on an integer without default".into())
                    }
                    (Ty::Named(n), None) => {
                        let all = matches!(self.p.type_def(n),
                            Some(TypeDef::Enum { variants, .. }) if variants.len() == seen.len());
                        ensure(all, || "a non-exhaustive match without default".into())?;
                    }
                    (Ty::Named(n), Some(_)) => {
                        let all = matches!(self.p.type_def(n),
                            Some(TypeDef::Enum { variants, .. }) if variants.len() == seen.len());
                        ensure(!all, || "an unreachable default".into())?;
                    }
                    _ => {}
                }
                let saved = self.in_match;
                self.in_match = true;
                let mut r = Ok(());
                for a in arms {
                    r = r.and_then(|_| self.block(&a.body));
                }
                if let Some(d) = default {
                    r = r.and_then(|_| self.block(d));
                }
                self.in_match = saved;
                r
            }
            StmtKind::Break | StmtKind::Continue => {
                ensure(self.loops > 0, || "a jump outside a loop".into())?;
                ensure(!self.in_match, || {
                    "break or continue inside a match arm".into()
                })
            }
            StmtKind::Return(e) => match (e, self.ret.clone()) {
                (None, Ty::Unit) => Ok(()),
                (Some(e), t) if t != Ty::Unit => {
                    let got = self.top_expr(e)?;
                    self.expect(&got, &t, "return value")
                }
                _ => Err("return does not match the return type".into()),
            },
            StmtKind::Block(b) => self.block(b),
            StmtKind::MatchSum { .. } => Err("a sum match is S1".into()),
        }
    }

    /// `cond` compares a counter to a small literal bound, and
    /// `body.stmts[at]` is `counter = counter + 1`; the body assigns the
    /// counter nowhere else.
    fn bounded_counter(&self, cond: &Expr, body: &Block, at: usize) -> R<()> {
        let mut test = cond;
        if let ExprKind::Binary {
            op: BinOp::And, l, ..
        } = &cond.kind
        {
            test = l;
        }
        let k = match &test.kind {
            ExprKind::Binary {
                op: BinOp::Lt | BinOp::Ge,
                l,
                r,
            } => match (&l.kind, &r.kind) {
                (ExprKind::Var(k), ExprKind::Int { value, .. }) if (0..=6).contains(value) => k,
                _ => return Err("loop condition is not counter < bound".into()),
            },
            _ => return Err("loop condition is not counter < bound".into()),
        };
        let bump_ok = match body.stmts.get(at).map(|s| &s.kind) {
            Some(StmtKind::Assign { place, value }) => {
                matches!(&place.kind, ExprKind::Var(n) if n == k)
                    && matches!(&value.kind, ExprKind::Binary { op: BinOp::Add, l, r }
                        if matches!(&l.kind, ExprKind::Var(n) if n == k)
                        && matches!(r.kind, ExprKind::Int { value: 1, .. }))
            }
            _ => false,
        };
        ensure(bump_ok, || {
            format!("the loop body does not start with {k} = {k} + 1")
        })?;
        let rest = Block {
            stmts: body.stmts[at + 1..].to_vec(),
        };
        ensure(!assigns(&rest, k), || {
            format!("the loop body assigns its counter {k}")
        })
    }

    /// `e` may be assigned or borrowed `&mut`.
    fn assignable(&self, e: &Expr) -> R<()> {
        match &e.kind {
            ExprKind::Var(n) => {
                let (t, k) = self.lookup(n)?;
                ensure(
                    matches!(k, Kind::Local | Kind::Param) && !t.is_view(),
                    || format!("`{n}` is not assignable"),
                )
            }
            ExprKind::Deref(r) => match &r.kind {
                ExprKind::Var(n) => {
                    let (t, _) = self.lookup(n)?;
                    ensure(matches!(t, Ty::Ref { mutable: true, .. }), || {
                        format!("*{n} through a shared reference")
                    })
                }
                _ => Err("deref of a non-variable".into()),
            },
            ExprKind::Field { e, .. } | ExprKind::Index { e, .. } => {
                if let ExprKind::Var(n) = &e.kind {
                    let (t, _) = self.lookup(n)?;
                    if t.is_view() {
                        return ensure(
                            matches!(
                                t,
                                Ty::Ref { mutable: true, .. } | Ty::Slice { mutable: true, .. }
                            ),
                            || format!("assignment through shared `{n}`"),
                        );
                    }
                }
                self.assignable(e)
            }
            _ => Err("not a place".into()),
        }
    }

    /// True when Rust knows the type of the integer expression `e` without
    /// its context: it holds a read of a variable with a declared type
    /// where the type flows to the result. Unsuffixed (`i32`) literals and
    /// `i32` range variables do not count; a unary operator passes the
    /// context's type down to its operand, a binary one unifies its sides.
    fn anchored(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Var(n) => !self.inferred.contains(n),
            ExprKind::Field { .. } | ExprKind::Index { .. } | ExprKind::Deref(_) => {
                root(e).is_some_and(|r| !self.inferred.contains(r))
            }
            ExprKind::Int { .. } | ExprKind::Bool(_) => false,
            ExprKind::Unary { e, .. } => self.anchored(e),
            ExprKind::Binary { l, r, .. } => self.anchored(l) || self.anchored(r),
            ExprKind::Cond { t, f, .. } => self.anchored(t) || self.anchored(f),
            ExprKind::Method {
                recv,
                m:
                    Method::WrappingAdd
                    | Method::WrappingSub
                    | Method::WrappingMul
                    | Method::WrappingNeg,
                ..
            } => self.anchored(recv),
            _ => true,
        }
    }

    fn ty_of(&self, e: &Expr) -> R<Ty> {
        Ok(match &e.kind {
            ExprKind::Int { value, ty } => {
                ensure(ty.contains(*value), || {
                    format!("literal {value} out of {ty:?}")
                })?;
                Ty::Int(*ty)
            }
            ExprKind::Bool(_) => Ty::Bool,
            ExprKind::Str(s) => {
                ensure(
                    s.chars()
                        .all(|c| c == '\n' || c == '\t' || (' '..='~').contains(&c)),
                    || "string literal outside printable ASCII".into(),
                )?;
                Ty::Str
            }
            ExprKind::Var(n) => self.lookup(n)?.0,
            ExprKind::Unary { op, e } => {
                let t = self.ty_of(e)?;
                ensure(
                    !matches!(e.kind, ExprKind::Int { .. }) || *op == UnOp::BitNot,
                    || "negation of a literal".into(),
                )?;
                match (op, &t) {
                    (UnOp::Neg, Ty::Int(i)) if i.signed() => t.clone(),
                    (UnOp::BitNot, Ty::Int(_)) => t.clone(),
                    (UnOp::Not, Ty::Bool) => Ty::Bool,
                    _ => return Err(format!("{op:?} on {t:?}")),
                }
            }
            ExprKind::Binary { op, l, r } => {
                let a = self.ty_of(l)?;
                let b = self.ty_of(r)?;
                self.expect(&b, &a, &format!("operands of {op:?}"))?;
                match op {
                    BinOp::And | BinOp::Or => {
                        self.expect(&a, &Ty::Bool, "logic operand")?;
                        Ty::Bool
                    }
                    BinOp::Eq | BinOp::Ne => {
                        ensure(
                            matches!(a, Ty::Int(_) | Ty::Bool) || self.is_enum(&a),
                            || format!("== on {a:?}"),
                        )?;
                        Ty::Bool
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        ensure(matches!(a, Ty::Int(_)), || format!("< on {a:?}"))?;
                        Ty::Bool
                    }
                    _ => {
                        ensure(matches!(a, Ty::Int(_)), || format!("{op:?} on {a:?}"))?;
                        a
                    }
                }
            }
            ExprKind::Cast { kind, ty, e } => {
                let t = self.ty_of(e)?;
                ensure(!matches!(e.kind, ExprKind::Int { .. }), || {
                    "cast of a literal".into()
                })?;
                if t == Ty::Int(Int::I32) {
                    // Otherwise rustc types the literals from the cast's
                    // target.
                    ensure(self.anchored(e), || {
                        format!("an i32 cast operand of unknown type: {e:?}")
                    })?;
                }
                let ok = match kind {
                    CastKind::As => matches!(t, Ty::Int(_) | Ty::Bool) || self.is_enum(&t),
                    CastKind::Checked => matches!(t, Ty::Int(_)),
                };
                ensure(ok, || format!("{kind:?} cast from {t:?}"))?;
                Ty::Int(*ty)
            }
            ExprKind::Call { func, args } => {
                let i = self
                    .p
                    .fns
                    .iter()
                    .position(|f| &f.name == func)
                    .ok_or_else(|| format!("no function {func}"))?;
                ensure(i < self.fn_index, || {
                    format!("call of {func} is not to an earlier function")
                })?;
                let f = &self.p.fns[i];
                ensure(f.params.len() == args.len(), || format!("arity of {func}"))?;
                for (k, (q, a)) in f.params.iter().zip(args).enumerate() {
                    self.arg(&q.ty, a)?;
                    // §6.3: a mutable borrow's root is mentioned by no other
                    // argument.
                    let is_mut = matches!(a.kind, ExprKind::Borrow { mutable: true, .. })
                        || matches!(
                            q.ty,
                            Ty::Ref { mutable: true, .. } | Ty::Slice { mutable: true, .. }
                        );
                    if is_mut {
                        let r = root(a).ok_or("a mutable argument that is not a place")?;
                        for (j, b) in args.iter().enumerate() {
                            ensure(j == k || !mentions(b, r), || {
                                format!(
                                    "call of {func}: `{r}` is borrowed mutably and mentioned again"
                                )
                            })?;
                        }
                        if let ExprKind::Borrow { e, .. } = &a.kind {
                            self.assignable(e)?;
                            // ... and not in its own indices.
                            let mut own = false;
                            visit(e, &mut |x| {
                                if let ExprKind::Index { idx, .. } = &x.kind {
                                    own |= mentions(idx, r);
                                }
                            });
                            ensure(!own, || format!("`{r}` indexes its own mutable borrow"))?;
                        }
                    }
                }
                f.ret.clone()
            }
            ExprKind::Builtin { f, args } => {
                match f {
                    Builtin::Abort => ensure(args.is_empty(), || "abort with arguments".into())?,
                    Builtin::Print | Builtin::Println => {
                        ensure(args.len() == 1, || "print arity".into())?;
                        let t = self.ty_of(&args[0])?;
                        let ok = match (&args[0].kind, &t) {
                            (ExprKind::Str(_), Ty::Str) => true,
                            (ExprKind::Borrow { mutable: false, .. }, Ty::Ref { inner, .. }) => {
                                matches!(**inner, Ty::Int(_) | Ty::Bool)
                            }
                            (ExprKind::Var(_), Ty::Ref { inner, .. }) => {
                                matches!(**inner, Ty::Int(_) | Ty::Bool)
                            }
                            _ => false,
                        };
                        ensure(ok, || format!("print of {:?}", args[0]))?;
                    }
                }
                Ty::Unit
            }
            ExprKind::Method { recv, m, args } => {
                let rt = self.ty_of(recv)?;
                ensure(!matches!(recv.kind, ExprKind::Int { .. }), || {
                    "a literal receiver".into()
                })?;
                let at: Vec<Ty> = args.iter().map(|a| self.ty_of(a)).collect::<R<_>>()?;
                let wrapping = matches!(
                    m,
                    Method::WrappingAdd
                        | Method::WrappingSub
                        | Method::WrappingMul
                        | Method::WrappingNeg
                );
                if wrapping && rt == Ty::Int(Int::I32) {
                    // An `i32` receiver needs a type Rust knows (E0689
                    // otherwise).
                    ensure(self.anchored(recv), || {
                        format!("an i32 receiver of unknown type: {recv:?}")
                    })?;
                }
                let inner = |t: &Ty| -> Option<Ty> {
                    match t {
                        Ty::Array(e, _)
                        | Ty::Vec(e)
                        | Ty::Slice { elem: e, .. }
                        | Ty::Option(e) => Some((**e).clone()),
                        _ => None,
                    }
                };
                match m {
                    Method::WrappingAdd | Method::WrappingSub | Method::WrappingMul => {
                        ensure(matches!(rt, Ty::Int(_)) && at.len() == 1, || {
                            "wrapping".into()
                        })?;
                        self.expect(&at[0], &rt, "wrapping operand")?;
                        rt
                    }
                    Method::WrappingNeg => {
                        ensure(matches!(rt, Ty::Int(_)) && at.is_empty(), || {
                            "wrapping_neg".into()
                        })?;
                        rt
                    }
                    Method::Len | Method::IsEmpty => {
                        ensure(
                            matches!(rt, Ty::Array(..) | Ty::Vec(_) | Ty::Slice { .. })
                                && at.is_empty(),
                            || format!("{m:?} on {rt:?}"),
                        )?;
                        if *m == Method::Len {
                            Ty::Int(Int::Usize)
                        } else {
                            Ty::Bool
                        }
                    }
                    Method::Push => {
                        ensure(matches!(rt, Ty::Vec(_)) && at.len() == 1, || "push".into())?;
                        self.assignable(recv)?;
                        let r = root(recv).ok_or("push on a non-place")?;
                        ensure(!mentions(&args[0], r), || {
                            "push of the vector itself".into()
                        })?;
                        self.expect(&at[0], &inner(&rt).unwrap_or(Ty::Unit), "pushed value")?;
                        Ty::Unit
                    }
                    Method::IsSome => {
                        ensure(matches!(rt, Ty::Option(_)) && at.is_empty(), || {
                            "is_some".into()
                        })?;
                        Ty::Bool
                    }
                    Method::Unwrap => {
                        ensure(matches!(rt, Ty::Option(_)) && at.is_empty(), || {
                            "unwrap".into()
                        })?;
                        inner(&rt).unwrap_or(Ty::Unit)
                    }
                    Method::UnwrapOr => {
                        ensure(matches!(rt, Ty::Option(_)) && at.len() == 1, || {
                            "unwrap_or".into()
                        })?;
                        let i = inner(&rt).unwrap_or(Ty::Unit);
                        self.expect(&at[0], &i, "unwrap_or default")?;
                        i
                    }
                    other => return Err(format!("method {other:?} is not generated")),
                }
            }
            ExprKind::Borrow { mutable, e } => Ty::Ref {
                inner: Box::new(self.ty_of(e)?),
                mutable: *mutable,
            },
            ExprKind::Deref(e) => match self.ty_of(e)? {
                Ty::Ref { inner, .. } => *inner,
                t => return Err(format!("deref of {t:?}")),
            },
            ExprKind::Field { e, name } => {
                let t = match self.ty_of(e)? {
                    Ty::Ref { inner, .. } => *inner,
                    t => t,
                };
                let Ty::Named(n) = &t else {
                    return Err(format!("field of {t:?}"));
                };
                let fields = self.struct_fields(n).ok_or("field of a non-struct")?;
                fields
                    .iter()
                    .find(|f| &f.name == name)
                    .map(|f| f.ty.clone())
                    .ok_or_else(|| format!("no field {n}.{name}"))?
            }
            ExprKind::Index { e, idx } => {
                let it = self.ty_of(idx)?;
                self.expect(&it, &Ty::Int(Int::Usize), "index")?;
                match self.ty_of(e)? {
                    Ty::Array(t, _) | Ty::Vec(t) | Ty::Slice { elem: t, .. } => *t,
                    t => return Err(format!("index into {t:?}")),
                }
            }
            ExprKind::StructLit { name, fields } => {
                let decl = self.struct_fields(name).ok_or("literal of a non-struct")?;
                ensure(decl.len() == fields.len(), || {
                    "struct literal fields".into()
                })?;
                for (d, (n, v)) in decl.iter().zip(fields) {
                    ensure(&d.name == n, || "struct literal field order".into())?;
                    let t = self.ty_of(v)?;
                    self.expect(&t, &d.ty, "struct field")?;
                }
                Ty::Named(name.clone())
            }
            ExprKind::ArrayLit { elem, elems } => {
                ensure(!elems.is_empty(), || "an empty array literal".into())?;
                for v in elems {
                    let t = self.ty_of(v)?;
                    self.expect(&t, elem, "array element")?;
                }
                Ty::Array(Box::new(elem.clone()), Len::Lit(elems.len() as u64))
            }
            ExprKind::ArrayRepeat { elem, value, len } => {
                let t = self.ty_of(value)?;
                self.expect(&t, elem, "array element")?;
                Ty::Array(Box::new(elem.clone()), len.clone())
            }
            ExprKind::VecLit { elem, elems } => {
                for v in elems {
                    let t = self.ty_of(v)?;
                    self.expect(&t, elem, "vector element")?;
                }
                Ty::Vec(Box::new(elem.clone()))
            }
            ExprKind::VecRepeat { elem, value, count } => {
                let t = self.ty_of(value)?;
                self.expect(&t, elem, "vector element")?;
                let c = self.ty_of(count)?;
                self.expect(&c, &Ty::Int(Int::Usize), "vector count")?;
                Ty::Vec(Box::new(elem.clone()))
            }
            ExprKind::None_(t) => {
                ensure(matches!(t, Ty::Option(_)), || {
                    "None without an option type".into()
                })?;
                t.clone()
            }
            ExprKind::Some_(e) => Ty::Option(Box::new(self.ty_of(e)?)),
            ExprKind::Variant { enum_name, variant } => {
                let ok = matches!(self.p.type_def(enum_name),
                    Some(TypeDef::Enum { variants, .. }) if variants.iter().any(|(v, _)| v == variant));
                ensure(ok, || format!("no variant {enum_name}::{variant}"))?;
                Ty::Named(enum_name.clone())
            }
            ExprKind::Cond { c, t, f } => {
                let ct = self.ty_of(c)?;
                self.expect(&ct, &Ty::Bool, "condition")?;
                let a = self.ty_of(t)?;
                let b = self.ty_of(f)?;
                self.expect(&b, &a, "branches")?;
                a
            }
            other => return Err(format!("{other:?} is not generated in S0")),
        })
    }

    /// An argument for a parameter of type `want`.
    fn arg(&self, want: &Ty, a: &Expr) -> R<()> {
        let got = self.ty_of(a)?;
        if self.same(&got, want) {
            // A value, or a reference passed through with exactly the type.
            ensure(
                !matches!(a.kind, ExprKind::Borrow { .. }) || want.is_view(),
                || "a borrow for a by-value parameter".into(),
            )?;
            return Ok(());
        }
        match (want, &a.kind, &got) {
            (
                Ty::Slice { elem, mutable },
                ExprKind::Borrow { mutable: m, .. },
                Ty::Ref { inner, .. },
            ) if m == mutable => match &**inner {
                Ty::Array(e, _) | Ty::Vec(e) => self.expect(e, elem, "slice element"),
                t => Err(format!("slice argument from {t:?}")),
            },
            // A `&mut T` reference passed on where `&T` is expected: Rust
            // reborrows it shared, C++ binds a `const T&` to it.
            (
                Ty::Ref {
                    inner: w,
                    mutable: false,
                },
                ExprKind::Var(_),
                Ty::Ref {
                    inner: g,
                    mutable: true,
                },
            ) => self.expect(g, w, "reference argument"),
            _ => Err(format!("argument of type {got:?} for {want:?}")),
        }
    }
}

fn body_mentions(b: &Block, name: &str) -> bool {
    let mut found = false;
    for_each_expr(b, &mut |e| found |= mentions(e, name));
    found
}

fn assigns(b: &Block, name: &str) -> bool {
    let mut found = false;
    for_each_stmt(b, &mut |s| {
        if let StmtKind::Assign { place, .. } = &s.kind {
            found |= root(place) == Some(name);
        }
    });
    for_each_expr(b, &mut |e| {
        visit(e, &mut |x| {
            if let ExprKind::Borrow { mutable: true, e } = &x.kind {
                found |= root(e) == Some(name);
            }
        })
    });
    found
}

fn for_each_stmt(b: &Block, f: &mut impl FnMut(&Stmt)) {
    for s in &b.stmts {
        f(s);
        match &s.kind {
            StmtKind::If { then, els, .. } => {
                for_each_stmt(then, f);
                if let Some(e) = els {
                    for_each_stmt(e, f);
                }
            }
            StmtKind::While { body, .. }
            | StmtKind::Loop { body }
            | StmtKind::ForRange { body, .. }
            | StmtKind::ForEach { body, .. }
            | StmtKind::Block(body) => for_each_stmt(body, f),
            StmtKind::Match { arms, default, .. } => {
                for a in arms {
                    for_each_stmt(&a.body, f);
                }
                if let Some(d) = default {
                    for_each_stmt(d, f);
                }
            }
            _ => {}
        }
    }
}

fn for_each_expr(b: &Block, f: &mut impl FnMut(&Expr)) {
    for_each_stmt(b, &mut |s| match &s.kind {
        StmtKind::Let { init, .. } => f(init),
        StmtKind::Assign { place, value } => {
            f(place);
            f(value);
        }
        StmtKind::Expr(e) | StmtKind::Return(Some(e)) => f(e),
        StmtKind::If { cond, .. } | StmtKind::While { cond, .. } => f(cond),
        StmtKind::ForRange { start, end, .. } => {
            f(start);
            f(end);
        }
        StmtKind::ForEach { iter, .. } => f(iter),
        StmtKind::Match { scrutinee, .. } => f(scrutinee),
        _ => {}
    });
}

#[test]
fn the_checker_rejects_what_it_should() {
    // A few hand-made violations, so that a passing run means something.
    let base = gen::program(3);
    let mut bad = base.clone();
    let main = bad.fns.last_mut().unwrap();
    main.body.stmts.insert(
        0,
        Stmt::new(StmtKind::Expr(Expr::new(ExprKind::Builtin {
            f: Builtin::Println,
            args: vec![Expr::new(ExprKind::Borrow {
                mutable: false,
                e: Box::new(Expr::new(ExprKind::Var("nowhere".into()))),
            })],
        }))),
    );
    assert!(Checker::new(&bad)
        .program()
        .unwrap_err()
        .contains("not in scope"));

    let mut bad = base.clone();
    bad.fns
        .last_mut()
        .unwrap()
        .body
        .stmts
        .insert(0, Stmt::new(StmtKind::Break));
    assert!(Checker::new(&bad).program().is_err());

    let mut bad = base.clone();
    bad.fns.last_mut().unwrap().body.stmts.pop();
    assert!(Checker::new(&bad).program().is_err());

    let mut bad = base;
    let main = bad.fns.last_mut().unwrap();
    main.body.stmts.insert(
        0,
        Stmt::new(StmtKind::Let {
            name: "zz".into(),
            ty: Ty::Int(Int::U8),
            init: Expr::new(ExprKind::Int {
                value: 1,
                ty: Int::I8,
            }),
        }),
    );
    assert!(Checker::new(&bad)
        .program()
        .unwrap_err()
        .contains("expected"));
}
