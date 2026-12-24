//! The code of a crate as the compiler gets it without its tests: which parts of std it names.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;
use syn::parse::{ParseStream, Parser};
use syn::visit_mut::VisitMut;
use syn::{Attribute, Item, Meta, UseTree};

/// The modules of std that reach nothing outside of the process, and names in it with no module.
const PURE: &[&str] = &[
    "alloc",
    "any",
    "array",
    "ascii",
    "borrow",
    "boxed",
    "cell",
    "char",
    "clone",
    "cmp",
    "collections",
    "convert",
    "default",
    "error",
    "fmt",
    "future",
    "hash",
    "hint",
    "iter",
    "marker",
    "mem",
    "num",
    "ops",
    "option",
    "pin",
    "prelude",
    "primitive",
    "rc",
    "result",
    "slice",
    "str",
    "string",
    "sync",
    "vec",
    "assert",
    "assert_eq",
    "assert_ne",
    "concat",
    "debug_assert",
    "format",
    "matches",
    "stringify",
    "unreachable",
    "write",
    "writeln",
    "u8",
    "u16",
    "u32",
    "u64",
    "u128",
    "usize",
    "i8",
    "i16",
    "i32",
    "i64",
    "i128",
    "isize",
    "f32",
    "f64",
];
/// Of `std::time` and `std::sync`: what asks the clock and what waits.
const NOT: &[&str] = &["std::time", "std::sync::mpsc"];
/// Macros that print, or run what no reader sees.
const MACROS: &[&str] = &[
    "print",
    "println",
    "eprint",
    "eprintln",
    "dbg",
    "asm",
    "global_asm",
    "include",
];

/// Whether code under `cfg(…)` is only in a build for tests.
fn tests_only(m: &Meta) -> bool {
    let inner = |l: &syn::MetaList| {
        let all = syn::punctuated::Punctuated::<Meta, syn::Token![,]>::parse_terminated;
        l.parse_args_with(all)
            .map(|p| p.into_iter().collect::<Vec<_>>())
            .unwrap_or_default()
    };
    match m {
        Meta::Path(p) => p.is_ident("test"),
        Meta::List(l) if l.path.is_ident("all") => inner(l).iter().any(tests_only),
        Meta::List(l) if l.path.is_ident("any") => {
            let of = inner(l);
            !of.is_empty() && of.iter().all(tests_only)
        }
        _ => false,
    }
}

fn is_test(code: &impl ToTokens) -> bool {
    let first = |input: ParseStream| {
        let attrs = input.call(Attribute::parse_outer)?;
        input.parse::<TokenStream>()?;
        Ok(attrs)
    };
    let attrs = first.parse2(code.to_token_stream()).unwrap_or_default();
    attrs.iter().any(|a| {
        let cfg = a.path().is_ident("cfg") && a.parse_args::<Meta>().is_ok_and(|m| tests_only(&m));
        cfg || a.path().is_ident("test")
    })
}

/// Takes the tests out.
struct NoTests;

impl VisitMut for NoTests {
    fn visit_file_mut(&mut self, f: &mut syn::File) {
        f.items.retain(|i| !is_test(i));
        syn::visit_mut::visit_file_mut(self, f);
    }
    fn visit_item_mod_mut(&mut self, m: &mut syn::ItemMod) {
        if let Some((_, items)) = &mut m.content {
            items.retain(|i| !is_test(i));
        }
        syn::visit_mut::visit_item_mod_mut(self, m);
    }
    fn visit_item_impl_mut(&mut self, i: &mut syn::ItemImpl) {
        i.items.retain(|i| !is_test(i));
        syn::visit_mut::visit_item_impl_mut(self, i);
    }
    fn visit_block_mut(&mut self, b: &mut syn::Block) {
        b.stmts.retain(|s| !is_test(s));
        syn::visit_mut::visit_block_mut(self, b);
    }
}

/// The paths a `use` brings in, each with the name it has here; `*` for all of a module.
fn used(tree: &UseTree, before: &[String], out: &mut Vec<(String, Vec<String>)>) {
    let with = |name: String| [before, &[name]].concat();
    match tree {
        UseTree::Path(p) => used(&p.tree, &with(p.ident.to_string()), out),
        UseTree::Group(g) => g.items.iter().for_each(|t| used(t, before, out)),
        UseTree::Glob(_) => out.push(("*".into(), with("*".into()))),
        UseTree::Name(n) if n.ident == "self" => out.push((before.last().cloned().unwrap_or_default(), before.into())),
        UseTree::Name(n) => out.push((n.ident.to_string(), with(n.ident.to_string()))),
        UseTree::Rename(r) if r.ident == "self" => out.push((r.rename.to_string(), before.into())),
        UseTree::Rename(r) => out.push((r.rename.to_string(), with(r.ident.to_string()))),
    }
}

/// Every `use`, also in functions, and every `extern crate`.
#[derive(Default)]
struct Names(Vec<(String, Vec<String>)>, Vec<String>);

impl VisitMut for Names {
    fn visit_item_use_mut(&mut self, u: &mut syn::ItemUse) {
        used(&u.tree, &[], &mut self.0);
    }
    fn visit_item_mut(&mut self, i: &mut Item) {
        match i {
            Item::ExternCrate(e) => {
                let name = e.rename.as_ref().map_or(&e.ident, |(_, n)| n);
                self.0.push((name.to_string(), vec![e.ident.to_string()]));
            }
            Item::ForeignMod(_) => self.1.push("extern functions".into()),
            _ => {}
        }
        syn::visit_mut::visit_item_mut(self, i);
    }
}

/// Every path of the code, also inside of macros; a macro's name ends with `!`.
fn paths(code: TokenStream, out: &mut Vec<Vec<String>>) {
    let all: Vec<TokenTree> = code.into_iter().collect();
    let colons = |i: usize| {
        let colon = |t: Option<&TokenTree>| matches!(t, Some(TokenTree::Punct(p)) if p.as_char() == ':');
        colon(all.get(i)) && colon(all.get(i + 1))
    };
    let mut i = 0;
    while i < all.len() {
        match &all[i] {
            TokenTree::Group(g) => paths(g.stream(), out),
            TokenTree::Ident(first) => {
                let mut path = vec![first.to_string()];
                while colons(i + 1) {
                    let Some(TokenTree::Ident(next)) = all.get(i + 3) else {
                        break;
                    };
                    path.push(next.to_string());
                    i += 3;
                }
                if matches!(all.get(i + 1), Some(TokenTree::Punct(p)) if p.as_char() == '!') {
                    path.last_mut().unwrap().push('!');
                }
                out.push(path);
            }
            _ => {}
        }
        i += 1;
    }
}

/// Why this path, with its first name put back to what it was brought in from, is not pure.
fn impure(path: &[String]) -> Option<String> {
    let last = path.last()?;
    if last.strip_suffix('!').is_some_and(|m| MACROS.contains(&m)) {
        return Some(last.clone());
    }
    if !["std", "alloc", "core"].contains(&path[0].as_str()) {
        return None;
    }
    let whole = path.join("::");
    let part = path.get(1)?.trim_end_matches('!');
    let not = NOT.iter().any(|n| whole == *n || whole.starts_with(&format!("{n}::")));
    (not || !PURE.contains(&part)).then_some(whole)
}

/// What is wrong with a file, and the modules it has in files of their own.
fn wrong(text: &str) -> (Vec<String>, Vec<String>) {
    let mut file = syn::parse_file(text).unwrap();
    NoTests.visit_file_mut(&mut file);
    let outside = |i: &Item| match i {
        Item::Mod(m) if m.content.is_none() => {
            assert!(
                !m.attrs.iter().any(|a| a.path().is_ident("path")),
                "a module with `path` is not followed"
            );
            Some(m.ident.to_string())
        }
        _ => None,
    };
    let modules = file.items.iter().filter_map(outside).collect();
    let mut names = Names::default();
    names.visit_file_mut(&mut file);
    let mut out = names.1;
    out.extend(names.0.iter().filter_map(|(_, p)| impure(p)));
    let short: BTreeMap<&str, &Vec<String>> = names.0.iter().map(|(n, p)| (n.as_str(), p)).collect();
    let mut all = Vec::new();
    paths(file.to_token_stream(), &mut all);
    for mut p in all {
        // A name of a name of a name: as many steps as there are names.
        for _ in 0..=short.len() {
            match short.get(p[0].as_str()) {
                Some(long) if long[0] != p[0] || long.len() > 1 => p = [long.as_slice(), &p[1..]].concat(),
                _ => break,
            }
            if ["std", "alloc", "core"].contains(&p[0].as_str()) {
                break;
            }
        }
        out.extend(impure(&p));
    }
    out.sort();
    out.dedup();
    (out, modules)
}

/// The file of module `name` declared in `file`.
fn file_of(file: &Path, name: &str) -> PathBuf {
    let dir = file.parent().unwrap();
    let stem = file.file_stem().unwrap().to_str().unwrap();
    let dir = if ["lib", "mod"].contains(&stem) {
        dir.to_path_buf()
    } else {
        dir.join(stem)
    };
    let one = dir.join(format!("{name}.rs"));
    if one.exists() {
        one
    } else {
        dir.join(name).join("mod.rs")
    }
}

pub fn of_folio_core() {
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../folio-core");
    assert!(!core.join("build.rs").exists(), "a build script can do anything");
    let manifest: toml::Table = std::fs::read_to_string(core.join("Cargo.toml"))
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        manifest.get("lib").is_none() && manifest["package"].get("build").is_none(),
        "code in another place"
    );
    let mut todo = vec![core.join("src/lib.rs")];
    let (mut seen, mut found) = (0, Vec::new());
    while let Some(file) = todo.pop() {
        let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let (bad, modules) = wrong(&text);
        found.extend(bad.iter().map(|b| format!("{}: {b}", file.display())));
        todo.extend(modules.iter().map(|m| file_of(&file, m)));
        seen += 1;
    }
    assert_eq!(found, [""; 0], "folio-core reaches out of the process");
    assert!(seen > 40, "{seen} files read");
}

pub fn finds_every_name() {
    for (code, wanted) in [
        ("use std::fs;", "std::fs"),
        ("use std::net::TcpStream;", "std::net::TcpStream"),
        ("use std::{fmt, fs::File};", "std::fs::File"),
        (
            "use std::{collections::{BTreeMap, HashMap}, net::{self, UdpSocket}};",
            "std::net",
        ),
        ("use std::fs as shelf;", "std::fs"),
        ("use std::{net as cable};", "std::net"),
        ("use std as s; fn f() { s::fs::read(\"x\"); }", "std::fs::read"),
        ("use std::{self as s}; type T = s::net::IpAddr;", "std::net::IpAddr"),
        ("use s::fs; use std as s;", "std::fs"),
        ("extern crate std as s; fn f() { s::env::var(\"x\"); }", "std::env::var"),
        ("use std::*;", "std::*"),
        ("fn f() { ::std::fs::remove_file(\"x\"); }", "std::fs::remove_file"),
        ("fn f() { use std::process::Command; }", "std::process::Command"),
        (
            "fn f() -> String { format!(\"{:?}\", std::fs::read(\"x\")) }",
            "std::fs::read",
        ),
        (
            "macro_rules! m { () => { std::net::TcpListener::bind(\"x\") } }",
            "std::net::TcpListener::bind",
        ),
        ("mod a { pub mod b { pub use std::os::fd; } }", "std::os::fd"),
        ("#[cfg(not(test))] use std::io;", "std::io"),
        ("#[cfg(any(test, windows))] use std::io;", "std::io"),
        ("fn f() { println!(\"x\"); }", "println!"),
        ("fn f() { std::eprintln!(\"x\"); }", "eprintln!"),
        ("fn f() { std::time::SystemTime::now(); }", "std::time::SystemTime::now"),
        ("fn f() { std::thread::spawn(|| ()); }", "std::thread::spawn"),
        (
            "unsafe extern \"C\" { fn open(p: *const u8) -> i32; }",
            "extern functions",
        ),
    ] {
        let found = wrong(code).0;
        assert!(found.iter().any(|f| f == wanted), "{code}: {found:?}");
    }
}

pub fn lets_pure_code_be() {
    for code in [
        "use std::{collections::BTreeMap, fmt::{self, Write as _}};",
        "mod net { pub fn fs() {} } fn f() { net::fs(); }",
        "/// Reads std::fs in a comment.\nfn f() -> &'static str { \"std::fs::read\" }",
        "#[cfg(test)] use std::fs;",
        "#[cfg(test)] mod tests { use std::net::TcpStream; }",
        "#[cfg(all(test, unix))] mod tests;",
        "#[test] fn t() { std::fs::read(\"x\"); }",
        "struct A; impl A { #[cfg(test)] fn t() { std::fs::read(\"x\"); } }",
        "fn f() { #[cfg(test)] println!(\"x\"); }",
    ] {
        assert_eq!(wrong(code), (Vec::new(), Vec::new()), "{code}");
    }
    assert_eq!(
        wrong("mod a; #[cfg(test)] mod b;").1,
        ["a"],
        "only the modules of the build are read"
    );
}
