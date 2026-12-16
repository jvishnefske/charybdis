struct G { id: i32 }
impl Drop for G { fn drop(&mut self) { print!("d{} ", self.id); } }
fn main() {
    { let _a = G { id: 1 }; { let _b = G { id: 2 }; } print!("mid "); }
    println!("end");
}
