struct G { id: i32 }
impl Drop for G { fn drop(&mut self) { print!("d{} ", self.id); } }
fn main() {
    { let _a = [G { id: 1 }, G { id: 2 }, G { id: 3 }]; }
    println!("end");
}
