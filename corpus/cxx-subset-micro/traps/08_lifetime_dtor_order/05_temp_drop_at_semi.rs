struct G { id: i32 }
impl Drop for G { fn drop(&mut self) { print!("d{} ", self.id); } }
fn use_g(g: &G) { print!("u{} ", g.id); }
fn main() {
    use_g(&G { id: 7 });
    println!("after");
}
