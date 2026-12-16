enum Val {
    Int(i32),
    Str(String),
}

fn measure(v: &Val) -> i32 {
    match v {
        Val::Int(n) => *n,
        Val::Str(s) => s.len() as i32,
    }
}

fn main() {
    let a = Val::Int(40);
    let b = Val::Str(String::from("abc"));
    println!("checksum={}", measure(&a) + measure(&b));
}
