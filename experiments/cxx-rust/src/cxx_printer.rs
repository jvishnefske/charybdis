//! Canonical C++17 printer for [`crate::slice_ir::Program`].

use crate::printer::{self, Dialect, PrimNames};
use crate::slice_ir::{BuiltinMethod, FuncDef, Program, StructDef, Ty};
use std::fmt::Write;

/// Prints `prog` in canonical C++17 vertical-slice form.
pub fn print_cxx(prog: &Program) -> String {
    let mut norm = prog.clone();
    norm.normalize();
    let mut out = String::new();
    out.push_str("#include \"slice_rt.hpp\"\n");

    for s in &norm.structs {
        out.push('\n');
        print_struct(&mut out, s);
    }

    // Forward declarations for non-main functions so call order never matters.
    let non_main: Vec<&FuncDef> = norm.funcs.iter().filter(|f| f.name != "main").collect();
    if !non_main.is_empty() {
        out.push('\n');
        for f in &non_main {
            print_sig(&mut out, f);
            out.push_str(";\n");
        }
    }

    for f in &norm.funcs {
        out.push('\n');
        print_func(&mut out, f);
    }
    out
}

/// Prints `ty` as a C++17 type.
pub fn print_ty(ty: &Ty) -> String {
    printer::ty::<Cxx>(ty)
}

/// C++17 spelling of the slice, for the shared [`printer`].
struct Cxx;

impl Dialect for Cxx {
    const INDENT: &'static str = "  ";
    const PRIMS: PrimNames = PrimNames {
        i32: "std::int32_t",
        i64: "std::int64_t",
        u32: "std::uint32_t",
        u64: "std::uint64_t",
        usize: "std::size_t",
        bool: "bool",
        void: "void",
    };

    fn array_ty(elem: &str, len: usize) -> String {
        format!("std::array<{elem}, {len}>")
    }

    fn vec_ty(elem: &str) -> String {
        format!("std::vector<{elem}>")
    }

    fn ref_ty(inner: &str, is_mut: bool) -> String {
        if is_mut {
            format!("{inner}&")
        } else {
            format!("const {inner}&")
        }
    }

    fn let_stmt(name: &str, ty: &Ty, is_mut: bool, init: &str) -> String {
        let qual = if is_mut { "" } else { "const " };
        format!("{qual}{} {name} = {init};", print_ty(ty))
    }

    fn cond_head(keyword: &str, cond: &str) -> String {
        format!("{keyword} ({cond}) {{")
    }

    fn for_head(var: &str, ty: &Ty, start: &str, end: &str) -> String {
        format!(
            "for ({} {var} = {start}; {var} < {end}; ++{var}) {{",
            print_ty(ty)
        )
    }

    fn print_stmt(arg: &str) -> String {
        format!("slice_rt::println({arg});")
    }

    /// Integer literals are wrapped in their fixed-width type so overload
    /// resolution and arithmetic match the Rust image exactly.
    fn int_lit(value: i64, ty: &Ty) -> String {
        let suffix = match ty {
            Ty::I32 => "",
            Ty::I64 => "LL",
            Ty::U32 => "U",
            Ty::U64 | Ty::USize => "ULL",
            _ => return value.to_string(),
        };
        format!("{}{{{value}{suffix}}}", print_ty(ty))
    }

    // C++ references auto-dereference and auto-borrow; copies are implicit.
    fn deref(inner: String) -> String {
        inner
    }

    fn borrow(inner: String, _is_mut: bool) -> String {
        inner
    }

    fn clone_of(inner: String) -> String {
        inner
    }

    fn cast(value: String, ty: String) -> String {
        format!("static_cast<{ty}>({value})")
    }

    fn method_call(receiver: String, method: BuiltinMethod, args: &[String]) -> String {
        let name = match method {
            BuiltinMethod::Len => "size",
            BuiltinMethod::Push => "push_back",
            BuiltinMethod::Pop => "pop_back",
        };
        format!("{receiver}.{name}({})", args.join(", "))
    }

    fn struct_lit(name: &str, fields: &[(String, String)]) -> String {
        let rendered: Vec<String> = fields.iter().map(|(f, v)| format!(".{f} = {v}")).collect();
        format!("{name}{{{}}}", rendered.join(", "))
    }

    fn array_lit(elem_ty: &Ty, elems: &[String]) -> String {
        format!(
            "std::array<{}, {}>{{{}}}",
            print_ty(elem_ty),
            elems.len(),
            elems.join(", ")
        )
    }

    fn vec_lit(elem_ty: &Ty, elems: &[String]) -> String {
        format!("std::vector<{}>{{{}}}", print_ty(elem_ty), elems.join(", "))
    }
}

fn print_struct(out: &mut String, s: &StructDef) {
    let _ = writeln!(out, "struct {} {{", s.name);
    for (fname, fty) in &s.fields {
        let _ = writeln!(out, "  {} {fname};", print_ty(fty));
    }
    out.push_str("};\n");
}

fn print_sig(out: &mut String, f: &FuncDef) {
    if f.name == "main" {
        out.push_str("int main()");
        return;
    }
    let _ = write!(out, "{} {}(", print_ty(&f.ret), f.name);
    for (i, p) in f.params.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "{} {}", print_ty(&p.ty), p.name);
    }
    out.push(')');
}

fn print_func(out: &mut String, f: &FuncDef) {
    print_sig(out, f);
    out.push_str(" {\n");
    printer::body::<Cxx>(out, &f.body);
    out.push_str("}\n");
}
