struct BoxVal { v: i32 }

fn main() {
    let b = BoxVal { v: 25 };
    let r: &BoxVal = &b;
    println!("checksum={}", r.v + 5);
}
