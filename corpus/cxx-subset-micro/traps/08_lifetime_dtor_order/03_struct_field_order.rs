struct G { id: i32 }
impl Drop for G { fn drop(&mut self) { print!("d{} ", self.id); } }
struct Pair { _first: G, _second: G }
fn main() {
    { let _p = Pair { _first: G { id: 1 }, _second: G { id: 2 } }; }
    println!("end");
}
