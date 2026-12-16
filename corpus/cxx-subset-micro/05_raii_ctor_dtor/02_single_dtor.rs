struct Guard { id: i32 }

impl Drop for Guard {
    fn drop(&mut self) {
        println!("drop={}", self.id);
    }
}

fn main() {
    {
        let g = Guard { id: 7 };
        println!("body={}", g.id);
    }
    println!("checksum=7");
}
