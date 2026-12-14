//! The runtime of the Rust side of the bijection (docs/bijection.md): the
//! counterparts of `charybdis.hpp` that Rust does not have built in.
//! Arithmetic needs nothing here: the subset's C++ helpers compute exactly
//! what Rust's operators compute with `overflow-checks = true`.
//!
//! SPDX-License-Identifier: AGPL-3.0-or-later

// A program uses only part of its runtime; the rest is not dead code of
// the program, so the lint is off for this module (and only here).
#![allow(dead_code)]

use std::io::Write;

/// Values `print` can write: the integers, `bool`, `str` and `String`.
pub trait Show {
    /// Appends the text of `self`.
    fn show(&self, out: &mut String);
}

macro_rules! show_int {
    ($($t:ty)*) => {$(
        impl Show for $t {
            fn show(&self, out: &mut String) {
                out.push_str(&self.to_string());
            }
        }
    )*};
}
show_int!(i8 i16 i32 i64 u8 u16 u32 u64 usize);

impl Show for bool {
    fn show(&self, out: &mut String) {
        out.push_str(if *self { "true" } else { "false" });
    }
}

impl Show for str {
    fn show(&self, out: &mut String) {
        out.push_str(self);
    }
}

impl Show for String {
    fn show(&self, out: &mut String) {
        out.push_str(self);
    }
}

fn write(s: &str) {
    let mut out = std::io::stdout().lock();
    // A failed write is ignored, as `fwrite` failures are on the C++ side.
    let _ = out.write_all(s.as_bytes());
    let _ = out.flush();
}

/// C++ `cb::print(x)`: writes `x` and flushes.
pub fn print<T: Show + ?Sized>(x: &T) {
    let mut s = String::new();
    x.show(&mut s);
    write(&s);
}

/// C++ `cb::println(x)`: writes `x`, a newline, and flushes.
pub fn println<T: Show + ?Sized>(x: &T) {
    let mut s = String::new();
    x.show(&mut s);
    s.push('\n');
    write(&s);
}

/// C++ `cb::abort()`.
pub fn abort() -> ! {
    std::process::abort()
}

/// S1. The bound of C++ `template <cb::Integer T>`: what the operators of
/// the subset need of a type parameter.
pub trait Integer:
    Copy
    + PartialEq
    + PartialOrd
    + Show
    + std::ops::Add<Output = Self>
    + std::ops::Sub<Output = Self>
    + std::ops::Mul<Output = Self>
    + std::ops::Div<Output = Self>
    + std::ops::Rem<Output = Self>
{
}

macro_rules! integer {
    ($($t:ty)*) => {$( impl Integer for $t {} )*};
}
integer!(i8 i16 i32 i64 u8 u16 u32 u64 usize);
