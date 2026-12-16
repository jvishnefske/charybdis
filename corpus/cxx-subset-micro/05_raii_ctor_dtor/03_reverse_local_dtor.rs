struct Guard { id: i32 }

impl Drop for Guard {
    fn drop(&mut self) {
        println!("drop={}", self.id);
    }
}

fn main() {
    {
        let a = Guard { id: 1 };
        let b = Guard { id: 2 };
        println!("in={},{}", a.id, b.id);
    }
    println!("checksum=12");
}
