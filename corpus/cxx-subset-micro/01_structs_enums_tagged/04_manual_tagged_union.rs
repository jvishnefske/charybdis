enum Tagged {
    I(i32),
    L(i64),
}

fn read_val(t: &Tagged) -> i64 {
    match t {
        Tagged::I(i) => *i as i64,
        Tagged::L(l) => *l,
    }
}

fn main() {
    let a = Tagged::I(42);
    let b = Tagged::L(1000);
    println!("checksum={}", read_val(&a) + read_val(&b));
}
