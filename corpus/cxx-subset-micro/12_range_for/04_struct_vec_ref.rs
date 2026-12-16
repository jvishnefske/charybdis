struct Item { k: i32, v: i32 }

fn main() {
    let items: Vec<Item> = vec![Item { k: 1, v: 10 }, Item { k: 2, v: 20 }, Item { k: 3, v: 30 }];
    let mut s: i32 = 0;
    for it in items.iter() {
        s += it.k * it.v;
    }
    println!("checksum={}", s);
}
