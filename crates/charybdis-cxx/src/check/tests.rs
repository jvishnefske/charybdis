//! Unit tests of the typing API ([`Env`]) and a few rules on hand-built
//! trees.

use super::*;
use crate::core::*;

fn e(k: ExprKind) -> Expr {
    Expr::new(k)
}

fn int(v: i128, ty: Int) -> Expr {
    e(ExprKind::Int { value: v, ty })
}

fn var(n: &str) -> Expr {
    e(ExprKind::Var(n.into()))
}

fn arr(t: Ty, n: u64) -> Ty {
    Ty::Array(Box::new(t), Len::Lit(n))
}

#[test]
fn literals_binary_operators_and_shifts() {
    let p = Program::default();
    let env = Env::new(&p);
    assert_eq!(env.type_of(&int(5, Int::U8)), Ok(Ty::Int(Int::U8)));
    let over = env.type_of(&int(256, Int::U8)).unwrap_err();
    assert_eq!(over.rule, "R-CORE-LITERAL");
    let add = e(ExprKind::Binary {
        op: BinOp::Add,
        l: Box::new(int(1, Int::I32)),
        r: Box::new(int(1, Int::I64)),
    });
    assert_eq!(env.type_of(&add).unwrap_err().rule, "R-CORE-TYPE");
    let shl = e(ExprKind::Binary {
        op: BinOp::Shl,
        l: Box::new(int(1, Int::U64)),
        r: Box::new(int(3, Int::U8)),
    });
    assert_eq!(env.type_of(&shl), Ok(Ty::Int(Int::U64)));
    let lt = e(ExprKind::Binary {
        op: BinOp::Lt,
        l: Box::new(e(ExprKind::Bool(true))),
        r: Box::new(e(ExprKind::Bool(false))),
    });
    assert_eq!(env.type_of(&lt).unwrap_err().rule, "R-CORE-TYPE");
}

#[test]
fn scopes_and_constants() {
    let mut p = Program::default();
    p.consts.push(Const {
        name: "N".into(),
        ty: Ty::Int(Int::Usize),
        value: int(4, Int::Usize),
        pos: Pos::default(),
    });
    let mut env = Env::new(&p);
    assert_eq!(env.type_of(&var("N")), Ok(Ty::Int(Int::Usize)));
    assert_eq!(env.type_of(&var("x")).unwrap_err().rule, "R-CORE-NAME");
    env.push();
    env.bind("x", Ty::Bool, LocalKind::Let);
    assert_eq!(env.type_of(&var("x")), Ok(Ty::Bool));
    assert!(env.name_taken("x") && env.name_taken("N"));
    env.pop();
    assert!(env.lookup("x").is_none());
    // `[T; N]` is `[T; 4]`.
    assert!(env.same(
        &Ty::Array(Box::new(Ty::Bool), Len::Const("N".into())),
        &arr(Ty::Bool, 4)
    ));
}

#[test]
fn coercions_at_arguments() {
    let p = Program::default();
    let env = Env::new(&p);
    let i = Ty::Int(Int::I32);
    let r = |t: Ty, m: bool| Ty::Ref {
        inner: Box::new(t),
        mutable: m,
    };
    let sl = |m: bool| Ty::Slice {
        elem: Box::new(Ty::Int(Int::I32)),
        mutable: m,
    };
    assert!(env.coerces(&r(arr(i.clone(), 3), false), &sl(false)));
    assert!(env.coerces(&r(Ty::Vec(Box::new(i.clone())), true), &sl(true)));
    assert!(env.coerces(&r(Ty::Vec(Box::new(i.clone())), true), &sl(false)));
    assert!(!env.coerces(&r(Ty::Vec(Box::new(i.clone())), false), &sl(true)));
    assert!(env.coerces(&r(Ty::String, false), &Ty::Str));
    assert!(env.coerces(&r(i.clone(), true), &r(i.clone(), false)));
    assert!(!env.coerces(&r(i.clone(), false), &r(i, true)));
}

#[test]
fn copy_and_clone_follow_bounds_boxes_and_destructors() {
    let mut p = Program::default();
    p.types.push(TypeDef::Struct {
        name: "D".into(),
        fields: vec![],
        methods: vec![],
        drop: Some(Block::default()),
        pos: Pos::default(),
    });
    let f = Function {
        name: "g".into(),
        generics: vec![("T".into(), vec![Bound::Integer]), ("U".into(), vec![])],
        receiver: None,
        params: vec![],
        ret: Ty::Unit,
        body: Block::default(),
        pos: Pos::default(),
    };
    let env = Env::for_function(&p, &f, None);
    assert!(env.is_copy(&Ty::Param("T".into())));
    assert!(!env.is_copy(&Ty::Param("U".into())));
    assert!(env.is_integer(&Ty::Param("T".into())));
    assert!(!env.is_clone(&Ty::Boxed(Box::new(Ty::Int(Int::I32)))));
    assert!(env.is_clone(&Ty::Vec(Box::new(Ty::String))));
    assert!(!env.is_clone(&Ty::Named("D".into())));
    assert!(env.has_drop(&Ty::Option(Box::new(Ty::Named("D".into())))));
}

#[test]
fn generic_calls_infer_their_parameters() {
    let t = Ty::Param("T".into());
    let mut p = Program::default();
    p.fns.push(Function {
        name: "m".into(),
        generics: vec![("T".into(), vec![Bound::Integer])],
        receiver: None,
        params: vec![
            Param {
                name: "a".into(),
                ty: t.clone(),
            },
            Param {
                name: "b".into(),
                ty: t.clone(),
            },
        ],
        ret: t,
        body: Block::default(),
        pos: Pos::default(),
    });
    let env = Env::new(&p);
    let call = |a: Expr, b: Expr| {
        e(ExprKind::Call {
            func: "m".into(),
            args: vec![a, b],
        })
    };
    assert_eq!(
        env.type_of(&call(int(1, Int::U16), int(2, Int::U16))),
        Ok(Ty::Int(Int::U16))
    );
    assert_eq!(
        env.type_of(&call(int(1, Int::U16), int(2, Int::U8)))
            .unwrap_err()
            .rule,
        "R-CORE-TYPE"
    );
    assert_eq!(
        env.type_of(&call(e(ExprKind::Bool(true)), e(ExprKind::Bool(true))))
            .unwrap_err()
            .rule,
        "R-CORE-GENERIC"
    );
}

#[test]
fn err_takes_its_type_from_the_expectation() {
    let p = Program::default();
    let env = Env::new(&p);
    let er = e(ExprKind::Err_(Box::new(int(1, Int::I32))));
    assert!(env.type_of(&er).is_err());
    let want = Ty::Result(Box::new(Ty::Bool), Box::new(Ty::Int(Int::I32)));
    assert_eq!(env.infer(&er, Some(&want)), Ok(want.clone()));
    assert!(env.expect(&er, &want).is_ok());
}

#[test]
fn rule_ids_are_unique_and_prefixed() {
    let mut seen = std::collections::BTreeSet::new();
    for (id, what) in RULES {
        assert!(id.starts_with("R-CORE-"), "{id}");
        assert!(!what.is_empty());
        assert!(seen.insert(*id), "{id} twice");
    }
}

#[test]
fn every_reported_rule_is_listed() {
    // The sources of the checker name only listed rules.
    let src = [
        include_str!("types.rs"),
        include_str!("rules.rs"),
        include_str!("moves.rs"),
    ]
    .concat();
    let listed: Vec<&str> = RULES.iter().map(|(id, _)| *id).collect();
    for (i, _) in src.match_indices("\"R-CORE-") {
        let rest = &src[i + 1..];
        let id = &rest[..rest.find('"').unwrap_or(rest.len())];
        assert!(listed.contains(&id), "{id} is reported but not in RULES");
    }
}
