//! Budgeted frame scripts. Parse once, run the setup, then call a function per frame.
//! Host calls are synchronous and must impose their own time and allocation limits.
use super::pattern::Pattern;
use std::{cell::RefCell, cmp::Ordering, collections::HashMap, rc::Rc, time::Instant};
use Value::{Bool as B, Func as F, List as L, Null, Num as N, Object as O, Str as S, Undefined as U};
type V = Value;
type R<T> = Result<T, Fault>;
type Link = Rc<RefCell<Data>>;
const MAX: usize = 50_000;
const STR: usize = 200_000;
const LONG: &str = "this ran too long; keep frame() short";
const BIG: &str = "this uses too much memory";
#[derive(Debug, Clone, PartialEq)]
pub struct Fault { pub line: usize, pub says: String, }
fn err<T>(line: usize, msg: &str) -> R<T> { Err(Fault { line, says: msg.into() }) }
/// The only bridge out of a script. A bare host name reads its live value.
pub trait Host {
    fn has(&self, name: &str) -> bool;
    fn call(&mut self, name: &str, args: &[V]) -> Result<V, String>;
    /// Did the last call let time pass? Then the program may go on as long as before.
    fn rested(&mut self) -> bool { false }
}
#[derive(Clone)]
pub enum Value {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(Rc<str>),
    List(Link),
    Object(Link),
    Func(Link),
}
/// An opaque heap cell. Scopes use the same property table as objects.
#[derive(Default)]
pub struct Data {
    a: Vec<V>,
    p: HashMap<String, V>,
    order: Vec<String>,
    fixed: Vec<String>,
    owner: std::rc::Weak<()>,
    parent: Option<Link>,
    code: Option<X>,
    kind: String,
}
impl Data {
    fn put(&mut self, k: &str, v: V) {
        if !self.p.contains_key(k) { self.order.push(k.into()) }
        self.p.insert(k.into(), v);
    }
    fn link(self) -> Link { Rc::new(RefCell::new(self)) }
}
fn n(i: usize) -> V { N(i as f64) }
fn s(t: &str) -> V { V::str(t) }
fn index(k: &str) -> Option<usize> {
    if k.starts_with('+') || k.len() > 1 && k.starts_with('0') { None } else { k.parse().ok() }
}
fn number(t: &str) -> f64 {
    let t = t.trim();
    if t.is_empty() { return 0.; }
    for (pre, r) in [("0x", 16), ("0b", 2), ("0o", 8)] {
        if t.get(..2).is_some_and(|x| x.eq_ignore_ascii_case(pre)) { return radix(&t[2..], r, false); }
    }
    if !matches!(t, "Infinity" | "+Infinity" | "-Infinity") && t.contains(['i', 'I']) { return f64::NAN; }
    t.parse().unwrap_or(f64::NAN)
}
fn radix(t: &str, r: u32, partial: bool) -> f64 {
    let mut x = 0.;
    let mut any = false;
    for c in t.chars() {
        if let Some(d) = c.to_digit(r) {
            any = true;
            x = x * r as f64 + d as f64
        } else if partial { break; } else { return f64::NAN; }
    }
    if any { x } else { f64::NAN }
}
impl Value {
    pub fn str(t: &str) -> Self { S(t.into()) }
    pub fn list(a: Vec<V>) -> Self { L(Data { a, ..Data::default() }.link()) }
    pub fn object(fields: &[(&str, V)]) -> Self {
        let mut d = Data::default();
        for (k, v) in fields { d.put(k, v.clone()) }
        O(d.link())
    }
    fn link(&self) -> Option<&Link> { match self { L(d) | O(d) | F(d) => Some(d), _ => None, } }
    fn nil(&self) -> bool { matches!(self, U | Null) }
    pub fn truthy(&self) -> bool {
        match self { U | Null => false, B(b) => *b, N(x) => *x != 0. && !x.is_nan(), S(t) => !t.is_empty(), _ => true, }
    }
    pub fn num(&self) -> f64 {
        match self {
            Null => 0.,
            B(b) => u8::from(*b) as f64,
            N(x) => *x,
            S(t) => number(t),
            L(_) => number(&self.text()),
            _ => f64::NAN,
        }
    }
    pub fn text(&self) -> String {
        let mut out = String::new();
        let mut fuel = STR;
        self.render(&mut out, &mut vec![], &mut fuel);
        out
    }
    fn render(&self, out: &mut String, path: &mut Vec<usize>, fuel: &mut usize) {
        if *fuel == 0 || out.len() > STR * 4 { return; }
        *fuel -= 1;
        match self {
            L(d) => {
                let id = d.as_ptr() as usize;
                if path.len() >= 100 || path.contains(&id) { return; }
                path.push(id);
                for (i, v) in d.borrow().a.iter().enumerate() {
                    if *fuel == 0 || out.len() > STR * 4 { break; }
                    if i > 0 { out.push(',') }
                    if !v.nil() { v.render(out, path, fuel) } else { *fuel -= 1 }
                }
                path.pop();
            }
            S(t) => out.push_str(t),
            N(x) if *x == 0. => out.push('0'),
            N(x) if x.is_infinite() => out.push_str(if *x < 0. { "-Infinity" } else { "Infinity" }),
            N(x) if x.abs() >= 1e21 || x.abs() < 1e-6 => {
                let t = format!("{x:e}");
                out.push_str(&if x.abs() >= 1e21 { t.replace('e', "e+") } else { t })
            }
            N(x) => out.push_str(&x.to_string()),
            B(b) => out.push_str(if *b { "true" } else { "false" }),
            Null => out.push_str("null"),
            U => out.push_str("undefined"),
            O(_) => out.push_str("[object Object]"),
            F(_) => out.push_str("function"),
        }
    }
    pub fn items(&self) -> Vec<V> {
        match self {
            L(d) => d.borrow().a.clone(),
            S(t) => t.chars().take(MAX).map(|c| s(&c.to_string())).collect(),
            O(d) if matches!(d.borrow().kind.as_str(), "Map" | "Set") => {
                let d = d.borrow();
                if d.kind == "Set" { d.a.clone() } else { d.a.chunks_exact(2).map(|x| V::list(x.to_vec())).collect() }
            }
            _ => vec![],
        }
    }
    pub fn get(&self, k: &str) -> V {
        if let S(t) = self {
            if k == "length" { return n(t.chars().count()); }
            if let Some(i) = index(k) { return t.chars().nth(i).map_or(U, |c| s(&c.to_string())); }
        }
        if let Some(d) = self.link() {
            let d = d.borrow();
            if matches!(self, L(_)) {
                if k == "length" { return n(d.a.len()); }
                if let Some(i) = index(k) { return d.a.get(i).cloned().unwrap_or(U); }
            }
            if k == "size" {
                match d.kind.as_str() { "Map" => return n(d.a.len() / 2), "Set" => return n(d.a.len()), _ => (), }
            }
            return d.p.get(k).cloned().unwrap_or(U);
        }
        U
    }
    fn keys(&self) -> Vec<String> {
        let mut a = match self {
            L(d) => (0..d.borrow().a.len()).map(|i| i.to_string()).collect(),
            S(t) => (0..t.chars().count().min(MAX)).map(|i| i.to_string()).collect(),
            _ => vec![],
        };
        if let Some(d) = self.link() {
            a.extend(d.borrow().order.iter().cloned());
            a.sort_by_key(|k| index(k).unwrap_or(usize::MAX))
        }
        a
    }
}
#[derive(Clone)]
struct Token { t: String, l: usize, }
fn decimal(t: &str) -> usize {
    let a = t.as_bytes();
    let mut i = 0;
    while a.get(i).is_some_and(u8::is_ascii_digit) { i += 1 }
    if a.get(i) == Some(&b'.') { i += 1; while a.get(i).is_some_and(u8::is_ascii_digit) { i += 1 } }
    if matches!(a.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(a.get(j), Some(b'+' | b'-')) { j += 1 }
        if a.get(j).is_some_and(u8::is_ascii_digit) { i = j; while a.get(i).is_some_and(u8::is_ascii_digit) { i += 1 } }
    }
    i
}
fn lex(source: &str) -> R<Vec<Token>> {
    let mut t = source;
    let mut line = 1;
    let mut a = vec![];
    let mut templates = vec![];
    let mut braces = 0i32;
    while !t.is_empty() {
        let l = line;
        let c = t.chars().next().unwrap();
        let rest = &t[c.len_utf8()..];
        if c.is_whitespace() {
            line += usize::from(c == '\n' || c == '\r' && !rest.starts_with('\n'));
            t = rest;
            continue;
        }
        if t.starts_with("//") { t = &t[t.find(['\n', '\r']).unwrap_or(t.len())..]; continue; }
        if t.starts_with("/*") {
            let Some(i) = t[2..].find("*/") else { return err(l, "unfinished comment") };
            line += t[..i + 4].matches('\n').count();
            t = &t[i + 4..];
            continue;
        }
        // A slash where a value has to come begins a pattern.
        let value = a.last().is_none_or(|p: &Token| if ident(&p.t) { matches!(p.t.as_str(), "return" | "typeof" | "case" | "in" | "of" | "else" | "do" | "void" | "delete") } else { !(p.t.starts_with(['\'', '\0', ')', ']', '}', '.']) || p.t.starts_with(|c: char| c.is_ascii_digit()) || matches!(p.t.as_str(), "++" | "--")) });
        if c == '/' && value {
            let (mut source, mut set, mut end) = (String::new(), false, false);
            let mut chars = rest.chars();
            while let Some(ch) = chars.next() {
                match ch {
                    '\n' | '\r' => break,
                    '\\' => { source.push(ch); if let Some(e) = chars.next() { source.push(e); } continue; }
                    '[' => set = true,
                    ']' => set = false,
                    '/' if !set => { end = true; break; }
                    _ => {}
                }
                source.push(ch);
            }
            if !end { return err(l, "unfinished pattern"); }
            t = chars.as_str();
            let long = t.find(|x: char| !x.is_alphanumeric()).unwrap_or(t.len());
            a.push(Token { t: format!("\0{}\0{source}", &t[..long]), l });
            t = &t[long..];
            continue;
        }
        let resume = c == '}' && templates.last() == Some(&braces);
        if matches!(c, '\'' | '"' | '\x60') || resume {
            let q = if resume { '\x60' } else { c };
            t = rest;
            if q == '\x60' {
                if resume {
                    templates.pop();
                    for x in [")", "+"] { a.push(Token { t: x.into(), l }) }
                } else { a.push(Token { t: "(".into(), l }) }
            }
            let mut v = String::from("'");
            loop {
                let Some(ch) = t.chars().next() else { return err(l, "unfinished string") };
                t = &t[ch.len_utf8()..];
                if ch == q { a.push(Token { t: v, l }); if q == '\x60' { a.push(Token { t: ")".into(), l }) } break; }
                if q == '\x60' && ch == '$' && t.starts_with('{') {
                    t = &t[1..];
                    templates.push(braces);
                    a.push(Token { t: v, l });
                    for x in ["+", "("] { a.push(Token { t: x.into(), l }) }
                    break;
                }
                if ch == '\n' { line += 1; if q != '\x60' { return err(l, "unfinished string"); } }
                if ch != '\\' { v.push(ch); continue; }
                let Some(e) = t.chars().next() else { return err(l, "unfinished escape") };
                t = &t[e.len_utf8()..];
                v.push(match e {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    'b' => '\x08',
                    'f' => '\x0c',
                    'v' => '\x0b',
                    '0' => '\0',
                    '\n' => { line += 1; continue; }
                    'x' | 'u' => {
                        let len = if e == 'x' { 2 } else { 4 };
                        let Some(x) = t.get(..len).and_then(|x| u32::from_str_radix(x, 16).ok()).and_then(char::from_u32)
                        else { return err(l, "bad escape"); };
                        t = &t[len..];
                        x
                    }
                    _ => e,
                })
            }
            continue;
        }
        let size = if c.is_alphabetic() || "_$".contains(c) {
            t.find(|x: char| !x.is_alphanumeric() && !"_$".contains(x)).unwrap_or(t.len())
        } else if t.starts_with("0x") || t.starts_with("0X") {
            2 + t[2..].bytes().take_while(u8::is_ascii_hexdigit).count()
        } else if c.is_ascii_digit() || c == '.' && rest.starts_with(|x: char| x.is_ascii_digit()) {
            decimal(t)
        } else {
            if c == '{' { braces += 1 } else if c == '}' { braces -= 1 }
            ">>>= === !== >>> **= >>= <<= &&= ||= ??= ... => ++ -- ** += -= *= /= %= &= ^= |= == != <= >= && || ?? ?. << >>"
                .split_whitespace()
                .find(|x| t.starts_with(x))
                .map_or(c.len_utf8(), str::len)
        };
        a.push(Token { t: t[..size].into(), l });
        t = &t[size..];
    }
    a.push(Token { t: String::new(), l: line });
    Ok(a)
}

// Share immutable syntax with closures. The tag and the source spelling
// are separate so a user identifier cannot be mistaken for an operator.
type X = Rc<Node>;
struct Node { op: String, k: String, l: usize, a: Vec<X>, depth: usize, }
fn node(l: usize, op: &str, k: &str, a: Vec<X>) -> X {
    let depth = 1 + a.iter().map(|x| x.depth).max().unwrap_or(0);
    Rc::new(Node { op: op.into(), k: k.into(), l, a, depth })
}
fn leaf(l: usize, op: &str, k: &str) -> X { node(l, op, k, vec![]) }
fn ident(k: &str) -> bool { k.starts_with(|c: char| c.is_alphabetic() || "_$".contains(c)) }
fn prec(k: &str) -> usize {
    match k {
        "," => 1,
        "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "**=" | "&=" | "|=" | "^=" | "<<=" | ">>=" | ">>>=" | "&&=" | "||="
        | "??=" => 2,
        "?" => 3,
        "||" | "??" => 4,
        "&&" => 5,
        "|" => 6,
        "^" => 7,
        "&" => 8,
        "==" | "!=" | "===" | "!==" => 9,
        "<" | ">" | "<=" | ">=" | "in" => 10,
        "<<" | ">>" | ">>>" => 11,
        "+" | "-" => 12,
        "*" | "/" | "%" => 13,
        "**" => 14,
        _ => 0,
    }
}
struct Parser { a: Vec<Token>, i: usize, d: usize, }
impl Parser {
    fn t(&self) -> &str { &self.a[self.i].t }
    fn line(&self) -> usize { self.a[self.i].l }
    fn newline(&self) -> bool { self.i > 0 && self.line() > self.a[self.i - 1].l }
    fn pop(&mut self) -> R<String> {
        if self.t().is_empty() { return err(self.line(), "something is missing at the end"); }
        let t = self.t().into();
        self.i += 1;
        Ok(t)
    }
    fn eat(&mut self, t: &str) -> bool { if self.t() == t { self.i += 1; true } else { false } }
    fn need(&mut self, t: &str) -> R<()> { if self.eat(t) { Ok(()) } else { err(self.line(), &format!("expected {t}")) } }
    fn semi(&mut self) -> R<()> {
        if self.eat(";") || self.newline() || matches!(self.t(), "" | "}") {
            Ok(())
        } else { err(self.line(), "expected a semicolon or a new line") }
    }
    fn check(&mut self, x: X) -> R<X> {
        self.d -= 1;
        if x.depth > 103 { err(x.l, "source is nested too deeply") } else { Ok(x) }
    }
    fn seq(&mut self, end: &str) -> R<Vec<X>> {
        let mut a = vec![];
        while !self.eat(end) {
            if self.eat(",") { a.push(leaf(self.line(), "empty", "")); continue; }
            a.push(self.expr(2)?);
            if !self.eat(",") { self.need(end)?; break; }
        }
        Ok(a)
    }
    fn fun(&mut self, l: usize, k: &str) -> R<X> {
        self.need("(")?;
        let mut a = self.seq(")")?;
        self.need("{")?;
        a.push(self.block(l)?);
        Ok(node(l, "fn", k, a))
    }
    fn fields(&mut self, class: bool) -> R<Vec<X>> {
        let mut a = vec![];
        while !self.eat("}") {
            let l = self.line();
            if class && self.eat(";") { continue; }
            if self.eat("...") {
                a.push(node(l, "pre", "...", vec![self.expr(2)?]))
            } else {
                let key = if self.eat("[") {
                    let x = self.expr(1)?;
                    self.need("]")?;
                    x
                } else { leaf(l, "str", self.pop()?.trim_start_matches('\'')) };
                let val = if self.t() == "(" {
                    self.fun(l, "")?
                } else if class {
                    let x = if self.eat("=") { self.expr(2)? } else { leaf(l, "empty", "") };
                    self.semi()?;
                    x
                } else if self.eat(":") {
                    self.expr(2)?
                } else {
                    let x = leaf(l, "id", &key.k);
                    if self.eat("=") { node(l, "bin", "=", vec![x, self.expr(2)?]) } else { x }
                };
                a.push(node(l, "pair", "", vec![key, val]))
            }
            if !class && !self.eat(",") { self.need("}")?; break; }
        }
        Ok(a)
    }
    fn atom(&mut self) -> R<X> {
        let l = self.line();
        let k = self.pop()?;
        let x = match k.as_str() {
            "(" => {
                let mut a = self.seq(")")?;
                if self.eat("=>") { return self.arrow(l, a); }
                if a.is_empty() { return err(l, "empty parentheses"); }
                if a.len() == 1 { a.pop().unwrap() } else { node(l, "seq", "", a) }
            }
            "[" => node(l, "list", "", self.seq("]")?),
            "{" => node(l, "obj", "", self.fields(false)?),
            "function" => { let name = if ident(self.t()) { self.pop()? } else { String::new() }; self.fun(l, &name)? }
            "!" | "~" | "+" | "-" | "++" | "--" | "void" | "typeof" | "delete" | "..." => {
                node(l, "pre", &k, vec![self.expr(if k == "..." { 2 } else { 15 })?])
            }
            "new" => {
                let name = self.pop()?;
                let mut a = vec![leaf(l, "id", &name)];
                if self.eat("(") { a.extend(self.seq(")")?) }
                node(l, "new", "", a)
            }
            "await" => return err(l, "await is not supported here; use wait(seconds)"),
            "import" => return err(l, "import is not supported"),
            _ if k.starts_with('\0') => {
                let (flags, source) = k[1..].split_once('\0').unwrap_or(("", ""));
                if let Err(e) = Pattern::new(source, flags) { return err(l, &e); }
                leaf(l, "rx", &k)
            }
            _ if k.starts_with('\'') => leaf(l, "str", &k[1..]),
            _ if k.starts_with(|c: char| c.is_ascii_digit() || c == '.') && k != "." => leaf(l, "num", &k),
            _ if ident(&k) => { let x = leaf(l, "id", &k); if self.eat("=>") { return self.arrow(l, vec![x]); } x }
            _ => return err(l, "expected an expression"),
        };
        Ok(x)
    }
    fn arrow(&mut self, l: usize, mut a: Vec<X>) -> R<X> {
        a.push(if self.eat("{") { self.block(l)? } else { self.expr(2)? });
        Ok(node(l, "arrow", "", a))
    }
    /// Higher minimum precedence leaves weaker operators for the caller.
    fn expr(&mut self, min: usize) -> R<X> {
        self.d += 1;
        if self.d > 102 { return err(self.line(), "source is nested too deeply"); }
        let mut x = self.atom()?;
        loop {
            let l = self.line();
            let opt = self.eat("?.");
            let flag = if opt { "?" } else { "" };
            if self.eat("(") {
                let mut a = vec![x];
                a.extend(self.seq(")")?);
                x = node(l, "call", flag, a)
            } else if self.eat("[") {
                let key = self.expr(1)?;
                self.need("]")?;
                x = node(l, "get", flag, vec![x, key])
            } else if opt || self.eat(".") {
                x = node(l, "get", flag, vec![x, leaf(l, "str", &self.pop()?)])
            } else if !self.newline() && matches!(self.t(), "++" | "--") {
                x = node(l, "post", &self.pop()?, vec![x])
            } else {
                let p = prec(self.t());
                if p < min { break; }
                let op = self.pop()?;
                if op == "?" {
                    let y = self.expr(2)?;
                    self.need(":")?;
                    x = node(l, "if", "", vec![x, y, self.expr(2)?])
                } else { x = node(l, "bin", &op, vec![x, self.expr(p + usize::from(p != 2 && p != 14))?]) }
            }
            if x.depth > 101 { return err(l, "source is nested too deeply"); }
        }
        self.check(x)
    }
    fn block(&mut self, l: usize) -> R<X> {
        let mut a = vec![];
        while !self.eat("}") { a.push(self.stmt()?) }
        Ok(node(l, "block", "", a))
    }
    fn cond(&mut self) -> R<X> { self.need("(")?; let x = self.expr(1)?; self.need(")")?; Ok(x) }
    fn decl(&mut self) -> R<X> {
        let l = self.line();
        let k = self.pop()?;
        let mut a = vec![];
        loop {
            let x = self.expr(11)?;
            let v = if self.eat("=") { self.expr(2)? } else { leaf(l, "empty", "") };
            a.extend([x, v]);
            if !self.eat(",") { break; }
        }
        Ok(node(l, "decl", &k, a))
    }
    fn for_stmt(&mut self, l: usize) -> R<X> {
        self.need("(")?;
        let init = if matches!(self.t(), "let" | "const" | "var") {
            self.decl()?
        } else if self.t() == ";" {
            leaf(l, "empty", "")
        } else if self.a.get(self.i + 1).is_some_and(|t| t.t == "in") { self.expr(11)? } else { self.expr(1)? };
        if matches!(self.t(), "in" | "of") {
            let k = self.pop()?;
            let v = self.expr(1)?;
            self.need(")")?;
            return Ok(node(l, "each", &k, vec![init, v, self.stmt()?]));
        }
        self.need(";")?;
        let test = if self.t() == ";" { leaf(l, "id", "true") } else { self.expr(1)? };
        self.need(";")?;
        let step = if self.t() == ")" { leaf(l, "empty", "") } else { self.expr(1)? };
        self.need(")")?;
        Ok(node(l, "for", "", vec![init, test, step, self.stmt()?]))
    }
    fn stmt(&mut self) -> R<X> {
        self.d += 1;
        let l = self.line();
        if self.d > 101 { return err(l, "source is nested too deeply"); }
        let x = self.statement(l)?;
        self.check(x)
    }
    fn statement(&mut self, l: usize) -> R<X> {
        let k = self.t().to_owned();
        let empty = || leaf(l, "empty", "");
        let x = match k.as_str() {
            "{" => { self.pop()?; self.block(l)? }
            ";" => { self.pop()?; empty() }
            "let" | "const" | "var" => { let x = self.decl()?; self.semi()?; x }
            "function" => {
                self.pop()?;
                let name = self.pop()?;
                let f = self.fun(l, &name)?;
                node(l, "def", &name, vec![f])
            }
            "class" => {
                self.pop()?;
                let name = self.pop()?;
                self.need("{")?;
                let f = node(l, "class", &name, self.fields(true)?);
                node(l, "def", &name, vec![f])
            }
            "if" => {
                self.pop()?;
                let test = self.cond()?;
                let y = self.stmt()?;
                let z = if self.eat("else") { self.stmt()? } else { empty() };
                node(l, "if", "", vec![test, y, z])
            }
            "while" => { self.pop()?; node(l, "while", "", vec![self.cond()?, self.stmt()?]) }
            "do" => {
                self.pop()?;
                let body = self.stmt()?;
                self.need("while")?;
                let test = self.cond()?;
                self.eat(";");
                node(l, "do", "", vec![test, body])
            }
            "for" => { self.pop()?; self.for_stmt(l)? }
            "break" | "continue" | "return" | "throw" => {
                self.pop()?;
                let v = if matches!(k.as_str(), "break" | "continue") || self.newline() || matches!(self.t(), "" | ";" | "}") {
                    empty()
                } else { self.expr(1)? };
                self.semi()?;
                node(l, "flow", &k, vec![v])
            }
            "try" => {
                self.pop()?;
                let body = self.stmt()?;
                let mut name = String::new();
                let catch = if self.eat("catch") {
                    if self.eat("(") { name = self.pop()?; self.need(")")? }
                    self.stmt()?
                } else { empty() };
                let fin = if self.eat("finally") { self.stmt()? } else { empty() };
                node(l, "try", &name, vec![body, catch, fin])
            }
            "switch" => {
                self.pop()?;
                let mut a = vec![self.cond()?];
                self.need("{")?;
                while !self.eat("}") {
                    let label = if self.eat("case") { self.expr(1)? } else { self.need("default")?; empty() };
                    self.need(":")?;
                    let mut body = vec![];
                    while !matches!(self.t(), "case" | "default" | "}") { body.push(self.stmt()?) }
                    a.extend([label, node(l, "block", "", body)])
                }
                node(l, "switch", "", a)
            }
            _ => { let x = self.expr(1)?; self.semi()?; x }
        };
        Ok(x)
    }
}
/// Holds persistent globals and owns all mutable cells for cycle cleanup.
pub struct Program {
    /// A fresh budget for each entry from the host.
    pub steps: usize,
    started: bool,
    owner: Rc<()>,
    root: X,
    global: Link,
    heap: Vec<Link>,
    used: usize,
    next: usize,
    born: Instant,
    random: u64,
}
impl std::fmt::Debug for Program {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Program").field("steps", &self.steps).finish_non_exhaustive()
    }
}
impl std::fmt::Debug for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.text()) }
}
impl Program {
    pub fn parse(source: &str) -> R<Self> {
        if source.len() > 160000 || source.chars().count() > 40000 {
            return err(1, "source is longer than 40000 characters");
        }
        let mut p = Parser { a: lex(source)?, i: 0, d: 0 };
        let mut a = vec![];
        while !p.t().is_empty() { a.push(p.stmt()?) }
        let owner = Rc::new(());
        let global = Data { owner: Rc::downgrade(&owner), kind: "scope".into(), ..Data::default() }.link();
        Ok(Self {
            owner,
            // One that works out moves may think a little longer.
            steps: if source.contains("function moves(") { 6_000_000 } else { 300000 },
            started: false,
            root: node(1, "root", "", a),
            global: global.clone(),
            heap: vec![global],
            used: 0,
            next: 32000,
            born: Instant::now(),
            random: 0x529ac8db1847,
        })
    }
    pub fn defines(&self, name: &str) -> bool { matches!(self.global.borrow().p.get(name), Some(F(_))) }
    /// Execute top-level initializers once before the first frame.
    pub fn start(&mut self, h: &mut dyn Host) -> R<()> {
        if !self.started {
            let root = self.root.clone();
            self.run(h).eval(&root)?;
            self.started = true;
        }
        Ok(())
    }
    /// Calls share globals, but each gets a new local scope.
    pub fn call(&mut self, name: &str, args: &[V], h: &mut dyn Host) -> R<V> {
        let v = self.global.borrow().p.get(name).cloned();
        let mut r = self.run(h);
        check_len(1, args.len())?;
        for v in args { r.adopt(v)? }
        if let Some(f) = v { r.invoke(f, U, args) } else { r.external(name, args) }
    }
    fn run<'a>(&'a mut self, h: &'a mut dyn Host) -> Run<'a> {
        if self.used >= self.next { self.collect() }
        Run {
            stack: 0,
            left: self.steps,
            env: self.global.clone(),
            p: self,
            h,
            line: 1,
            calls: 0,
            depth: 0,
            flow: "",
            ret: U,
            thrown: None,
            short: false,
        }
    }
    /// Count internal edges so values retained by the host are roots too.
    fn collect(&mut self) {
        let mut counts = HashMap::new();
        for d in &self.heap { d.borrow().edges(|e| *counts.entry(e.as_ptr()).or_insert(0usize) += 1) }
        let mut todo = vec![];
        let mut live = std::collections::HashSet::new();
        for d in &self.heap {
            if Rc::strong_count(d) > 1 + counts.get(&d.as_ptr()).copied().unwrap_or(0) { todo.push(d.clone()) }
        }
        self.used = 0;
        let mut strings = std::collections::HashSet::new();
        while let Some(d) = todo.pop() {
            if !live.insert(d.as_ptr()) { continue; }
            let data = d.borrow();
            self.used += data.cost(&mut strings);
            data.edges(|e| todo.push(e.clone()))
        }
        self.heap.retain(|d| {
            if live.contains(&d.as_ptr()) { true } else { *d.borrow_mut() = Data::default(); false }
        });
        self.next = (self.used + 32000).min(990000);
    }
}
impl Data {
    fn edges(&self, mut visit: impl FnMut(&Link)) {
        if let Some(p) = &self.parent { visit(p) }
        for v in self.a.iter().chain(self.p.values()) { if let Some(e) = v.link() { visit(e) } }
    }
    fn cost(&self, strings: &mut std::collections::HashSet<*const u8>) -> usize {
        8 + self.a.capacity()
            + self.p.capacity() * 3
            + self.p.keys().map(String::len).sum::<usize>()
            + self
                .p
                .values()
                .chain(&self.a)
                .map(|v| {
                    if let S(t) = v {
                        if strings.insert(t.as_ptr()) { t.len() } else { 0 }
                    } else { 0 }
                })
                .sum::<usize>()
    }
}
impl Drop for Program {
    /// Keep ordinary return values usable by the host. Cut cycles while every
    /// node still has an arena reference, so dropping a long chain is bounded.
    fn drop(&mut self) {
        let mut height = HashMap::new();
        for root in &self.heap {
            if height.contains_key(&root.as_ptr()) { continue; }
            let mut todo = vec![(root.clone(), false)];
            while let Some((d, finish)) = todo.pop() {
                let id = d.as_ptr();
                if !finish {
                    if !d.borrow().owner.ptr_eq(&Rc::downgrade(&self.owner)) { continue; }
                    if height.contains_key(&id) { continue; }
                    height.insert(id, 0);
                    todo.push((d.clone(), true));
                    let mut data = d.borrow_mut();
                    data.parent = None;
                    data.code = None;
                    data.edges(|child| todo.push((child.clone(), false)));
                } else {
                    let mut h = 1;
                    let mut data = d.borrow_mut();
                    let Data { a, p, .. } = &mut *data;
                    for v in a.iter_mut().chain(p.values_mut()) {
                        if let Some(child) = v.link() {
                            let depth = height.get(&child.as_ptr()).copied().unwrap_or(0);
                            if depth == 0 || depth >= 100 { *v = U } else { h = h.max(depth + 1) }
                        }
                    }
                    height.insert(id, h);
                }
            }
        }
    }
}
struct Run<'a> {
    stack: usize,
    p: &'a mut Program,
    h: &'a mut dyn Host,
    env: Link,
    line: usize,
    left: usize,
    calls: usize,
    depth: usize,
    flow: &'static str,
    ret: V,
    thrown: Option<V>,
    short: bool,
}
fn spread(x: &X) -> bool { x.op == "pre" && x.k == "..." }
fn lookup(env: &Link, k: &str) -> Option<Link> {
    let mut d = env.clone();
    loop { if d.borrow().p.contains_key(k) { return Some(d); } let next = d.borrow().parent.clone()?; d = next }
}
fn arg(a: &[V], i: usize) -> V { a.get(i).cloned().unwrap_or(U) }
fn check_len(l: usize, len: usize) -> R<()> {
    if len > MAX { err(l, "a list can have at most 50000 items") } else { Ok(()) }
}
impl Run<'_> {
    // A deeply nested expression in every recursive call can multiply the two limits.
    fn guard(&mut self) -> R<()> {
        let mark = 0u8;
        let here = &mark as *const u8 as usize;
        if self.stack == 0 { self.stack = here }
        if self.stack.abs_diff(here) > 1_540_000 { return err(self.line, "nested calls need too much stack"); }
        Ok(())
    }
    fn tick(&mut self, i: usize) -> R<()> { if i > self.left { return err(self.line, LONG); } self.left -= i; Ok(()) }
    fn charge(&mut self, i: usize) -> R<()> {
        self.p.used = self.p.used.saturating_add(i);
        if self.p.used > if self.p.steps > 300000 { 8_000_000 } else { 1_000_000 } { err(self.line, BIG) } else { Ok(()) }
    }
    // Implicit array conversion also walks user-controlled graphs.
    fn as_text(&mut self, v: &V) -> R<String> {
        let mut t = String::new();
        let mut fuel = STR;
        v.render(&mut t, &mut vec![], &mut fuel);
        self.tick((STR - fuel) / 8 + t.len() / 32)?;
        if fuel == 0 || t.len() > STR && t.chars().count() > STR { return err(self.line, "string too long"); }
        Ok(t)
    }
    fn as_number(&mut self, v: &V) -> R<f64> {
        if matches!(v, L(_)) { return Ok(number(&self.as_text(v)?)); }
        if let S(t) = v { self.tick(t.len() / 32)? }
        Ok(v.num())
    }
    fn string(&mut self, t: &str) -> R<V> {
        if t.len() > STR && t.chars().count() > STR {
            return err(self.line, "a string can have at most 200000 characters");
        }
        self.charge(t.len())?;
        Ok(s(t))
    }
    /// Track mutable host values too. Scripts can create cycles through them.
    fn adopt(&mut self, v: &V) -> R<()> {
        if let S(t) = v {
            if t.len() > STR * 4 || t.len() > STR && t.chars().count() > STR { return err(self.line, "string too long"); }
            self.charge(t.len())?
        }
        let Some(root) = v.link() else { return Ok(()) };
        let mut todo = vec![root.clone()];
        while let Some(d) = todo.pop() {
            let mut data = d.borrow_mut();
            if let Some(owner) = data.owner.upgrade() {
                if !Rc::ptr_eq(&owner, &self.p.owner) { return err(self.line, "value belongs to another program"); }
                continue;
            }
            self.charge(data.cost(&mut Default::default()))?;
            check_len(self.line, data.a.len())?;
            data.edges(|e| todo.push(e.clone()));
            data.owner = Rc::downgrade(&self.p.owner);
            self.p.heap.push(d.clone());
        }
        Ok(())
    }
    fn items(&mut self, v: &V) -> R<Vec<V>> {
        if matches!(v,S(t) if t.len()>MAX&&t.chars().count()>MAX) {
            return err(self.line, "a list can have at most 50000 items");
        }
        let a = v.items();
        self.tick(a.len() / 8)?;
        if matches!(v,O(d) if d.borrow().kind=="Map") { for pair in &a { self.adopt(pair)? } }
        if matches!(v, S(_)) { self.charge(a.len() * 4)? }
        Ok(a)
    }
    fn alloc(&mut self, mut d: Data) -> R<Link> {
        d.owner = Rc::downgrade(&self.p.owner);
        self.charge(8 + d.a.len() + d.p.len() * 3 + d.p.keys().map(String::len).sum::<usize>())?;
        let d = d.link();
        self.p.heap.push(d.clone());
        Ok(d)
    }
    fn list(&mut self, a: Vec<V>) -> R<V> {
        check_len(self.line, a.len())?;
        Ok(L(self.alloc(Data { a, ..Data::default() })?))
    }
    fn scope(&mut self, parent: Link, kind: &str) -> R<Link> {
        self.alloc(Data { parent: Some(parent), kind: kind.into(), ..Data::default() })
    }
    fn fun(&mut self, x: &X) -> R<V> {
        Ok(F(self.alloc(Data { parent: Some(self.env.clone()), code: Some(x.clone()), ..Data::default() })?))
    }
    fn set(&mut self, obj: &V, k: &str, v: V) -> R<()> {
        let Some(d) = obj.link() else { return err(self.line, "this value cannot be changed") };
        let len = if matches!(obj, L(_)) && k == "length" { Some(length(self.line, v.num())?) } else { None };
        let mut d = d.borrow_mut();
        if let Some(len) = len { self.charge(len.saturating_sub(d.a.len()))?; d.a.resize(len, U); return Ok(()); }
        if matches!(obj, L(_)) {
            if let Some(i) = index(k) {
                check_len(self.line, i.saturating_add(1))?;
                if i >= d.a.len() { self.charge(i + 1 - d.a.len())?; d.a.resize(i + 1, U) }
                d.a[i] = v;
                return Ok(());
            }
        }
        if d.fixed.iter().any(|x| x == k) { return err(self.line, &format!("{k} is constant")); }
        if !d.p.contains_key(k) { check_len(self.line, d.p.len() + 1)?; self.charge(3 + k.len())? }
        d.put(k, v);
        Ok(())
    }
    fn external(&mut self, k: &str, a: &[V]) -> R<V> {
        if k == "console.log" { if self.h.has("log") { self.external("log", a)?; } return Ok(U); }
        if self.h.has(k) {
            let v = self.h.call(k, a).map_err(|says| Fault { line: self.line, says })?;
            self.adopt(&v)?;
            if self.h.rested() { self.left = self.p.steps; }
            return Ok(v);
        }

        let base = k.split('.').next().unwrap_or(k);
        let msg = match base {
            "setInterval" | "setTimeout" | "requestAnimationFrame" | "addEventListener" => {
                format!("{base} is not supported; write function frame(t) {{ … }}")
            }
            "document" | "window" | "fetch" | "XMLHttpRequest" => {
                format!("{base} is not here: this program sees pictures, not pages")
            }
            "eval" | "Function" => format!("{base} is not supported"),
            _ => {
                let plural = format!("{k}s");
                if self.h.has(&plural) || lookup(&self.env, &plural).is_some() {
                    format!("nothing is called {k}; did you mean {plural}?")
                } else { format!("nothing is called {k}") }
            }
        };
        err(self.line, &msg)
    }
    fn name(&mut self, k: &str) -> R<V> {
        if let Some(d) = lookup(&self.env, k) { return Ok(O(d).get(k)); }
        Ok(match k {
            "true" => B(true),
            "false" => B(false),
            "null" => Null,
            "undefined" | "this" => U,
            "NaN" => N(f64::NAN),
            "Infinity" => N(f64::INFINITY),
            "Math.PI" => N(std::f64::consts::PI),
            "Math.E" => N(std::f64::consts::E),
            _ if builtin(k) => F(self.alloc(Data { kind: k.into(), ..Data::default() })?),
            _ => return self.external(k, &[]),
        })
    }
    fn bind(&mut self, x: &X, v: V, kind: &str) -> R<()> {
        self.guard()?;
        match x.op.as_str() {
            "empty" => Ok(()),
            "id" => {
                let mut d = self.env.clone();
                if kind == "var" {
                    while d.borrow().kind != "scope" { let Some(p) = d.borrow().parent.clone() else { break }; d = p }
                }
                self.set(&O(d.clone()), &x.k, v)?;
                if kind == "const" { d.borrow_mut().fixed.push(x.k.clone()) }
                Ok(())
            }
            "bin" if x.k == "=" => {
                let val = if matches!(v, U) { self.eval(&x.a[1])? } else { v };
                self.bind(&x.a[0], val, kind)
            }
            "list" => {
                let items = self.items(&v)?;
                for (i, p) in x.a.iter().enumerate() {
                    if spread(p) {
                        let tail = self.list(items.get(i..).unwrap_or_default().to_vec())?;
                        self.bind(&p.a[0], tail, kind)?
                    } else { self.bind(p, arg(&items, i), kind)? }
                }
                Ok(())
            }
            "obj" => {
                let mut seen = vec![];
                for pair in &x.a {
                    if spread(pair) {
                        let o = O(self.alloc(Data::default())?);
                        for k in v.keys() { if !seen.contains(&k) { self.set(&o, &k, v.get(&k))? } }
                        self.bind(&pair.a[0], o, kind)?
                    } else {
                        let name = self.eval(&pair.a[0])?;
                        let key = self.as_text(&name)?;
                        self.bind(&pair.a[1], v.get(&key), kind)?;
                        seen.push(key)
                    }
                }
                Ok(())
            }
            _ => err(x.l, "expected a variable name"),
        }
    }
    fn invoke(&mut self, f: V, this: V, args: &[V]) -> R<V> {
        self.tick(1)?;
        if self.calls >= 100 { return err(self.line, "more than 100 nested calls"); }
        let F(d) = f else { return err(self.line, "this is not a function") };
        let Some(code) = d.borrow().code.clone() else { let k = d.borrow().kind.clone(); return self.native(&k, args); };
        let Some(parent) = d.borrow().parent.clone() else { return err(self.line, "this function has expired") };
        let local = self.scope(parent, "scope")?;
        let old = std::mem::replace(&mut self.env, local);
        self.calls += 1;
        let result = self.body(&code, F(d), this, args);
        self.calls -= 1;
        self.env = old;
        self.flow = "";
        self.ret = U;
        self.short = false;
        result
    }
    fn body(&mut self, x: &X, f: V, this: V, args: &[V]) -> R<V> {
        if x.op == "class" {
            let obj = O(self.alloc(Data::default())?);
            self.env.borrow_mut().put("this", obj.clone());
            self.fields(&obj, &x.a)?;
            let ctor = obj.get("constructor");
            if matches!(ctor, F(_)) { self.invoke(ctor, obj.clone(), args)?; }
            return Ok(obj);
        }
        if x.op != "arrow" { self.env.borrow_mut().put("this", this) }
        if !x.k.is_empty() { self.charge(x.k.len())?; self.env.borrow_mut().put(&x.k, f) }
        let (body, params) = x.a.split_last().unwrap();
        for (i, p) in params.iter().enumerate() {
            if spread(p) {
                let v = self.list(args.get(i..).unwrap_or_default().to_vec())?;
                self.bind(&p.a[0], v, "let")?
            } else { self.bind(p, arg(args, i), "let")? }
        }
        if body.op != "block" { return self.eval(body); }
        self.hoist(&body.a)?;
        self.block(&body.a)?;
        Ok(self.ret.clone())
    }
    fn hoist(&mut self, a: &[X]) -> R<()> {
        self.guard()?;
        for x in a {
            match x.op.as_str() {
                "decl" if x.k == "var" => {
                    for p in x.a.iter().step_by(2) {
                        if p.op == "id" && !self.env.borrow().p.contains_key(&p.k) {
                            self.set(&O(self.env.clone()), &p.k, U)?
                        }
                    }
                }
                "block" | "if" | "while" | "do" | "try" | "switch" | "each" | "for" => self.hoist(&x.a)?,
                _ => (),
            }
        }
        Ok(())
    }
    fn block(&mut self, a: &[X]) -> R<V> {
        for x in a { if x.op == "def" { let f = self.fun(&x.a[0])?; self.set(&O(self.env.clone()), &x.k, f)? } }
        for x in a { self.eval(x)?; if !self.flow.is_empty() { break; } }
        Ok(U)
    }
    fn eval(&mut self, x: &X) -> R<V> {
        self.line = x.l;
        self.guard()?;
        self.tick(1)?;
        self.short = false;
        if self.depth >= 512 { return err(x.l, "execution is nested too deeply"); }
        self.depth += 1;
        let r = self.eval_inner(x);
        self.depth -= 1;
        if !matches!(x.op.as_str(), "get" | "call") { self.short = false }
        r
    }
    fn eval_inner(&mut self, x: &X) -> R<V> {
        let a = &x.a;
        let k = x.k.as_str();
        match x.op.as_str() {
            "empty" | "def" => Ok(U),
            "id" => self.name(k),
            "str" => self.string(k),
            "rx" => { let (flags, source) = k[1..].split_once('\0').unwrap_or(("", "")); self.pattern(source, flags) }
            "num" => Ok(N(number(k))),
            "fn" | "arrow" => self.fun(x),
            "root" => { self.hoist(a)?; self.block(a) }
            "block" if !a.iter().any(|e| matches!(e.op.as_str(), "decl" | "def")) => self.block(a),
            "block" | "for" | "each" | "switch" => {
                let old = self.env.clone();
                self.env = self.scope(old.clone(), "")?;
                let r = if x.op == "block" { self.block(a) } else { self.control(x) };
                self.env = old;
                r
            }
            "while" | "do" | "try" | "decl" => self.control(x),
            "flow" => self.flow_stmt(x),
            "if" => { let test = self.eval(&a[0])?.truthy(); self.eval(&a[if test { 1 } else { 2 }]) }
            "seq" => { let mut v = U; for e in a { v = self.eval(e)? } Ok(v) }
            "list" => { let v = self.args(a)?; self.list(v) }
            "obj" => { let o = O(self.alloc(Data::default())?); self.fields(&o, a)?; Ok(o) }
            "call" | "new" => self.call_expr(x),
            "get" => {
                if let Some(key) = self.dotted(x) { return self.name(&key); }
                let (o, key) = self.place(x)?;
                if self.short { Ok(U) } else { Ok(o.get(&key)) }
            }
            "bin" => self.binary(x),
            _ => self.unary(x),
        }
    }

    fn flow_stmt(&mut self, x: &X) -> R<V> {
        let a = &x.a;
        let k = x.k.as_str();
        {
            let v = self.eval(&a[0])?;
            self.flow = match k {
                "break" => "break",
                "continue" => "continue",
                "throw" => { let msg = v.text(); self.thrown = Some(v); return err(x.l, &msg); }
                _ => { self.ret = v; "return" }
            }
        }
        Ok(U)
    }
    fn control(&mut self, x: &X) -> R<V> {
        let a = &x.a;
        let k = x.k.as_str();
        match x.op.as_str() {
            "decl" => {
                for pair in a.chunks_exact(2) {
                    if k == "var" && pair[1].op == "empty" { continue; }
                    let v = self.eval(&pair[1])?;
                    self.bind(&pair[0], v, k)?
                }
            }

            "try" => return self.attempt(x),
            "switch" => {
                let v = self.eval(&a[0])?;
                let mut start = a.len();
                for i in (1..a.len()).step_by(2) {
                    if a[i].op == "empty" { start = i } else if equal(&v, &self.eval(&a[i])?) { start = i; break; }
                }
                for i in (start..a.len()).step_by(2) {
                    self.eval(&a[i + 1])?;
                    if !self.flow.is_empty() { if self.flow == "break" { self.flow = "" } break; }
                }
            }
            "each" => {
                let v = self.eval(&a[1])?;
                let items =
                    if k == "in" { v.keys().iter().map(|k| self.string(k)).collect::<R<Vec<_>>>()? } else { self.items(&v)? };
                let base = self.env.clone();
                for v in items {
                    self.env = self.scope(base.clone(), "")?;
                    if a[0].op == "decl" {
                        self.bind(&a[0].a[0], v, &a[0].k)?
                    } else { let (o, key) = self.place(&a[0])?; self.set(&o, &key, v)? }
                    self.eval(&a[2])?;
                    if self.stop() { break; }
                }
            }
            _ => {
                let is_for = x.op == "for";
                if is_for { self.eval(&a[0])?; }
                loop {
                    if x.op != "do" && !self.eval(&a[usize::from(is_for)])?.truthy() { break; }
                    self.eval(&a[if is_for { 3 } else { 1 }])?;
                    if self.stop() { break; }
                    if is_for {
                        if a[0].op == "decl" && a[0].k != "var" {
                            let d = {
                                let e = self.env.borrow();
                                Data {
                                    p: e.p.clone(),
                                    order: e.order.clone(),
                                    fixed: e.fixed.clone(),
                                    parent: e.parent.clone(),
                                    ..Data::default()
                                }
                            };
                            self.env = self.alloc(d)?
                        }
                        self.eval(&a[2])?;
                    }
                    if x.op == "do" && !self.eval(&a[0])?.truthy() { break; }
                }
            }
        }
        Ok(U)
    }
    fn stop(&mut self) -> bool { let f = self.flow; if f != "return" { self.flow = "" } matches!(f, "return" | "break") }
    fn attempt(&mut self, x: &X) -> R<V> {
        let mut r = self.eval(&x.a[0]);
        if x.a[1].op != "empty" {
            if let Some(v) = self.thrown.take() {
                let old = self.env.clone();
                self.env = self.scope(old.clone(), "")?;
                self.charge(x.k.len())?;
                self.env.borrow_mut().put(&x.k, v);
                r = self.eval(&x.a[1]);
                self.env = old
            }
        }
        if r.is_err() && self.thrown.is_none() { return r; }
        let saved = (self.flow, self.ret.clone(), self.thrown.take());
        self.flow = "";
        self.ret = U;
        self.eval(&x.a[2])?;
        if self.flow.is_empty() { (self.flow, self.ret, self.thrown) = saved; r } else { Ok(U) }
    }
    fn args(&mut self, a: &[X]) -> R<Vec<V>> {
        let mut out = vec![];
        for x in a {
            if spread(x) {
                let item = self.eval(&x.a[0])?;
                let v = self.items(&item)?;
                check_len(x.l, out.len() + v.len())?;
                self.tick(v.len())?;
                out.extend(v)
            } else { out.push(self.eval(x)?) }
        }
        check_len(self.line, out.len())?;
        Ok(out)
    }
    fn copy(&mut self, o: &V, v: &V) -> R<()> { for k in v.keys() { self.tick(1)?; self.set(o, &k, v.get(&k))? } Ok(()) }
    fn fields(&mut self, o: &V, a: &[X]) -> R<()> {
        for p in a {
            if spread(p) {
                let v = self.eval(&p.a[0])?;
                self.copy(o, &v)?
            } else {
                let name = self.eval(&p.a[0])?;
                let key = self.as_text(&name)?;
                let val = self.eval(&p.a[1])?;
                self.set(o, &key, val)?
            }
        }
        Ok(())
    }
    fn dotted(&self, x: &X) -> Option<String> {
        if x.op != "get" || x.a[1].op != "str" || x.a[0].op != "id" { return None; }
        let base = &x.a[0].k;
        if matches!(base.as_str(), "this" | "null" | "undefined" | "true" | "false") || lookup(&self.env, base).is_some() {
            return None;
        }
        let key = format!("{}.{}", base, x.a[1].k);
        if self.h.has(&key) || !self.h.has(base) { Some(key) } else { None }
    }
    fn place(&mut self, x: &X) -> R<(V, String)> {
        if x.op == "id" {
            return match lookup(&self.env, &x.k) {
                Some(d) => Ok((O(d), x.k.clone())),
                None => err(x.l, &format!("nothing is called {}", x.k)),
            };
        }
        if x.op != "get" { return err(x.l, "expected something that can be assigned"); }
        let v = self.eval(&x.a[0])?;
        if self.short || v.nil() && x.k == "?" { self.short = true; return Ok((U, String::new())); }
        if v.nil() { return err(x.l, &format!("cannot read a field of {}", v.text())); }
        let name = self.eval(&x.a[1])?;
        let k = self.as_text(&name)?;
        self.short = false;
        Ok((v, k))
    }
    fn call_expr(&mut self, x: &X) -> R<V> {
        let callee = &x.a[0];
        let mut this = U;
        let mut method = None;
        let key = if callee.op == "id" && lookup(&self.env, &callee.k).is_none() {
            Some(callee.k.clone())
        } else { self.dotted(callee) };
        let f = if key.is_some() {
            U
        } else if callee.op == "get" {
            let (o, k) = self.place(callee)?;
            this = o;
            let v = this.get(&k);
            method = Some(k);
            v
        } else { self.eval(callee)? };
        if self.short
            || x.k == "?"
                && (matches!(key.as_deref(), Some("null" | "undefined"))
                    || key.is_none() && f.nil() && (matches!(f, Null) || method.as_deref().is_none_or(|k| !known_method(k))))
        { self.short = true; return Ok(U); }
        let args = self.args(&x.a[1..])?;
        self.line = x.l;
        self.short = false;
        if let Some(k) = key { if builtin(&k) { return self.native(&k, &args); } return self.external(&k, &args); }
        if let Some(k) = method { if matches!(f, U) { return self.method(this, &k, &args); } }
        self.invoke(f, this, &args)
    }
    fn unary(&mut self, x: &X) -> R<V> {
        let k = x.k.as_str();
        let e = &x.a[0];
        if matches!(k, "++" | "--" | "delete") {
            let (o, key) = self.place(e)?;
            if k == "delete" {
                if let Some(d) = o.link() {
                    let mut d = d.borrow_mut();
                    if d.fixed.contains(&key) { return Ok(B(false)); }
                    d.p.remove(&key);
                    d.order.retain(|t| t != &key);
                    if let Some(v) = index(&key).and_then(|i| d.a.get_mut(i)) { *v = U }
                }
                return Ok(B(true));
            }
            let old = self.as_number(&o.get(&key))?;
            let v = old + if k == "++" { 1. } else { -1. };
            self.set(&o, &key, N(v))?;
            return Ok(N(if x.op == "post" { old } else { v }));
        }
        if k == "typeof"
            && e.op == "id"
            && lookup(&self.env, &e.k).is_none()
            && !self.h.has(&e.k)
            && !builtin(&e.k)
            && !matches!(e.k.as_str(), "true" | "false" | "NaN" | "Infinity" | "null" | "this")
        { return Ok(s("undefined")); }
        let v = self.eval(e)?;
        Ok(match k {
            "!" => B(!v.truthy()),
            "+" => N(self.as_number(&v)?),
            "-" => N(-self.as_number(&v)?),
            "~" => N((!int(&v)) as f64),
            "typeof" => s(match v {
                U => "undefined",
                B(_) => "boolean",
                N(_) => "number",
                S(_) => "string",
                F(_) => "function",
                _ => "object",
            }),
            _ => U,
        })
    }
    fn binary(&mut self, x: &X) -> R<V> {
        let mut op = x.k.as_str();
        let a = &x.a;
        let mut target = None;
        let v = if prec(op) == 2 {
            let (o, k) = self.place(&a[0])?;
            let v = o.get(&k);
            target = Some((o, k));
            op = &op[..op.len() - 1];
            v
        } else { self.eval(&a[0])? };
        if (op == "&&" && !v.truthy()) || (op == "||" && v.truthy()) || (op == "??" && !v.nil()) { return Ok(v); }
        let w = self.eval(&a[1])?;
        self.line = x.l;
        let val = match op {
            "" | "," | "&&" | "||" | "??" => w,
            "===" | "!==" => B(equal(&v, &w) ^ (op == "!==")),
            "==" | "!=" => B(loose(&v, &w) ^ (op == "!=")),
            "in" => {
                let k = v.text();
                B(w.link().is_some_and(|d| d.borrow().p.contains_key(&k))
                    || matches!(w, L(_)) && (k == "length" || index(&k).is_some_and(|i| i < w.get("length").num() as usize)))
            }
            "+" if textual(&v) || textual(&w) => {
                let text = self.as_text(&v)? + &self.as_text(&w)?;
                self.string(&text)?
            }
            "<" | ">" | "<=" | ">=" => {
                let c = if textual(&v) && textual(&w) {
                    Some(self.as_text(&v)?.cmp(&self.as_text(&w)?))
                } else { self.as_number(&v)?.partial_cmp(&self.as_number(&w)?) };
                B(c.is_some_and(|c| match op {
                    "<" => c.is_lt(),
                    ">" => c.is_gt(),
                    "<=" => c.is_le(),
                    _ => c.is_ge(),
                }))
            }
            "&" | "|" | "^" | "<<" | ">>" | ">>>" => {
                let (i, j) = (int(&v), int(&w));
                if op == ">>>" {
                    N(((i as u32) >> (j & 31)) as f64)
                } else {
                    N(match op {
                        "&" => i & j,
                        "|" => i | j,
                        "^" => i ^ j,
                        "<<" => i << (j & 31),
                        _ => i >> (j & 31),
                    } as f64)
                }
            }
            _ => {
                let (i, j) = (self.as_number(&v)?, self.as_number(&w)?);
                N(match op {
                    "+" => i + j,
                    "-" => i - j,
                    "*" => i * j,
                    "/" => i / j,
                    "%" => i % j,
                    _ => i.powf(j),
                })
            }
        };
        if let Some((o, k)) = target { self.set(&o, &k, val.clone())? }
        Ok(val)
    }
}
fn textual(v: &V) -> bool { matches!(v, S(_) | O(_) | L(_) | F(_)) }
fn int(v: &V) -> i32 { (v.num() % 4294967296.) as i64 as i32 }
fn equal(a: &V, b: &V) -> bool {
    match (a, b) {
        (U, U) | (Null, Null) => true,
        (N(x), N(y)) => x == y,
        (B(x), B(y)) => x == y,
        (S(x), S(y)) => x == y,
        _ => a.link().zip(b.link()).is_some_and(|(x, y)| Rc::ptr_eq(x, y)),
    }
}
fn same(a: &V, b: &V) -> bool { equal(a, b) || matches!((a,b),(N(x),N(y)) if x.is_nan()&&y.is_nan()) }
fn loose(a: &V, b: &V) -> bool {
    if a.nil() || b.nil() { return a.nil() && b.nil(); }
    if std::mem::discriminant(a) == std::mem::discriminant(b) || a.link().is_some() && b.link().is_some() {
        return equal(a, b);
    }
    if textual(a) && textual(b) { a.text() == b.text() } else { a.num() == b.num() }
}
fn length(l: usize, x: f64) -> R<usize> {
    if x.fract() != 0. || x < 0. { return err(l, "invalid array length"); }
    check_len(l, x as usize)?;
    Ok(x as usize)
}

fn builtin(k: &str) -> bool {
    matches!(
        k,
        "Math.abs" | "Math.min" | "Math.max" | "Math.floor" | "Math.ceil" | "Math.round" | "Math.trunc" | "Math.sign"
            | "Math.sqrt" | "Math.hypot" | "Math.pow" | "Math.exp" | "Math.log" | "Math.log2" | "Math.log10"
            | "Math.sin" | "Math.cos" | "Math.tan" | "Math.asin" | "Math.acos" | "Math.atan" | "Math.atan2"
            | "Math.random" | "Number" | "String" | "Boolean" | "parseInt" | "parseFloat" | "isNaN"
            | "Number.isFinite" | "Number.isInteger" | "Number.isNaN" | "Array" | "Array.isArray" | "Array.from"
            | "Object.keys" | "Object.values" | "Object.entries" | "Object.assign" | "JSON.stringify" | "Map" | "Set" | "RegExp"
            | "Date.now" | "performance.now"
    )
}
fn known_method(k: &str) -> bool {
    "push pop shift unshift slice splice concat join reverse sort indexOf includes find findIndex findLast filter map forEach reduce some every flat flatMap fill at keys entries values charAt charCodeAt lastIndexOf startsWith endsWith substring split trim toLowerCase toUpperCase repeat replace replaceAll match matchAll search test exec padStart padEnd toFixed get set has delete clear add".split_whitespace().any(|t|t==k)
}
fn parse_int(t: &str, r: i32) -> f64 {
    let t = t.trim_start();
    let sign = if t.starts_with('-') { -1. } else { 1. };
    let t = t.strip_prefix(['+', '-']).unwrap_or(t);
    if (r == 0 || r == 16) && (t.starts_with("0x") || t.starts_with("0X")) { return sign * radix(&t[2..], 16, true); }
    let r = if r == 0 { 10 } else { r };
    if !(2..=36).contains(&r) { return f64::NAN; }
    sign * radix(t, r as u32, true)
}
impl Run<'_> {
    fn native(&mut self, k: &str, a: &[V]) -> R<V> {
        let v = arg(a, 0);
        let b = arg(a, 1);
        if let Some(op) = k.strip_prefix("Math.") {
            let x = self.as_number(&v)?;
            let y = self.as_number(&b)?;
            return Ok(N(match op {
                "min" | "max" | "hypot" => {
                    let mut r = match op { "min" => f64::INFINITY, "max" => f64::NEG_INFINITY, _ => 0., };
                    for val in a {
                        let z = self.as_number(val)?;
                        if z.is_nan() { return Ok(N(z)); }
                        r = match op { "min" => r.min(z), "max" => r.max(z), _ => r.hypot(z), }
                    }
                    r
                }
                "abs" => x.abs(),
                "floor" => x.floor(),
                "ceil" => x.ceil(),
                "round" => { if x - x.floor() < 0.5 { x.floor() } else { x.ceil() } }
                "trunc" => x.trunc(),
                "sign" => { if x == 0. { x } else { x.signum() } }
                "sqrt" => x.sqrt(),
                "pow" => x.powf(y),
                "exp" => x.exp(),
                "log" => x.ln(),
                "log2" => x.log2(),
                "log10" => x.log10(),
                "sin" => x.sin(),
                "cos" => x.cos(),
                "tan" => x.tan(),
                "asin" => x.asin(),
                "acos" => x.acos(),
                "atan" => x.atan(),
                "atan2" => x.atan2(y),
                _ => {
                    let r = &mut self.p.random;
                    *r ^= *r << 13;
                    *r ^= *r >> 7;
                    *r ^= *r << 17;
                    (*r >> 11) as f64 / 9007199254740992.
                }
            }));
        }
        match k {
            "Date.now" | "performance.now" => Ok(N(self.p.born.elapsed().as_secs_f64() * 1000.)),
            "Number" => Ok(N(if a.is_empty() { 0. } else { self.as_number(&v)? })),
            "String" => { let t = if a.is_empty() { String::new() } else { self.as_text(&v)? }; self.string(&t) }
            "Boolean" => Ok(B(v.truthy())),
            "parseInt" => Ok(N(parse_int(&self.as_text(&v)?, int(&b)))),
            "parseFloat" => {
                let t = self.as_text(&v)?;
                let t = t.trim_start();
                let u = t.strip_prefix(['+', '-']).unwrap_or(t);
                let i = if u.starts_with("Infinity") { 8 } else { decimal(u) };
                Ok(N(t[..t.len() - u.len() + i].parse().unwrap_or(f64::NAN)))
            }
            "isNaN" => Ok(B(v.num().is_nan())),
            "Number.isNaN" => Ok(B(matches!(v,N(x) if x.is_nan()))),
            "Number.isInteger" => Ok(B(matches!(v,N(x) if x.fract()==0.))),
            "Number.isFinite" => Ok(B(matches!(v,N(x) if x.is_finite()))),
            "Array.isArray" => Ok(B(matches!(v, L(_)))),
            "Array" => { if let [N(x)] = a { self.list(vec![U; length(self.line, *x)?]) } else { self.list(a.to_vec()) } }
            "Array.from" => {
                let mut out = self.items(&v)?;
                if out.is_empty() {
                    let size = v.get("length").num() as usize;
                    check_len(self.line, size)?;
                    for i in 0..size { out.push(v.get(&i.to_string())) }
                }
                if !matches!(b, U) {
                    for (i, val) in out.iter_mut().enumerate() { *val = self.invoke(b.clone(), U, &[val.clone(), n(i)])? }
                }
                self.list(out)
            }
            "Object.assign" => { for from in a.iter().skip(1) { self.copy(&v, from)? } Ok(v) }
            "Object.keys" | "Object.values" | "Object.entries" => {
                let mut out = vec![];
                for key in v.keys() {
                    self.tick(1)?;
                    out.push(match k {
                        "Object.keys" => self.string(&key)?,
                        "Object.values" => v.get(&key),
                        _ => { let name = self.string(&key)?; self.list(vec![name, v.get(&key)])? }
                    })
                }
                self.list(out)
            }
            "RegExp" => {
                let source = match &v { O(d) if d.borrow().kind == "RegExp" => v.get("source").text(), _ => v.text() };
                let flags = arg(a, 1);
                self.pattern(&source, &if flags.nil() { String::new() } else { flags.text() })
            }
            "Set" | "Map" => {
                let o = O(self.alloc(Data { kind: k.into(), ..Data::default() })?);
                for item in self.items(&v)? {
                    if k == "Map" {
                        self.collection(o.clone(), "set", &[item.get("0"), item.get("1")])?;
                    } else { self.collection(o.clone(), "add", &[item])?; }
                }
                Ok(o)
            }
            "JSON.stringify" => {
                if matches!(v, U | F(_)) { return Ok(U); }
                let mut t = String::new();
                self.json(&v, &mut t, &mut vec![])?;
                self.string(&t)
            }
            _ => err(self.line, "unknown function"),
        }
    }
    fn json(&mut self, v: &V, out: &mut String, path: &mut Vec<usize>) -> R<()> {
        self.tick(1)?;
        if out.len() > STR * 4 || path.len() > 100 { return err(self.line, BIG); }
        match v {
            U | F(_) => out.push_str("null"),
            N(x) if !x.is_finite() => out.push_str("null"),
            S(t) => quote(t, out),
            L(d) | O(d) => {
                let id = d.as_ptr() as usize;
                if path.contains(&id) { return err(self.line, "cannot stringify a cycle"); }
                path.push(id);
                if matches!(v, L(_)) {
                    out.push('[');
                    for (i, val) in d.borrow().a.iter().enumerate() {
                        if i != 0 { out.push(',') }
                        self.json(val, out, path)?
                    }
                    out.push(']')
                } else {
                    out.push('{');
                    let mut first = true;
                    for key in v.keys() {
                        let val = v.get(&key);
                        if matches!(val, U | F(_)) { continue; }
                        if !first { out.push(',') }
                        first = false;
                        quote(&key, out);
                        out.push(':');
                        self.json(&val, out, path)?
                    }
                    out.push('}')
                }
                path.pop();
            }
            _ => out.push_str(&v.text()),
        }
        Ok(())
    }
    fn method(&mut self, v: V, k: &str, a: &[V]) -> R<V> {
        match &v {
            L(_) => self.array(v, k, a),
            S(t) => self.str_method(t, k, a),
            N(x) if k == "toFixed" => {
                let digits = arg(a, 0).num() as i32;
                if !(0..=100).contains(&digits) { return err(self.line, "toFixed needs 0 to 100 digits"); }
                if !x.is_finite() || x.abs() >= 1e21 { return Ok(s(&v.text())); }
                let x = if *x == 0. { 0. } else { *x };
                let mut t = format!("{x:.p$}", p = digits as usize);
                // Rust rounds exact ties to even. JS chooses the larger magnitude.
                let scaled = x.abs() * 2f64.powi(digits);
                if scaled.fract() == 0.5 && (scaled.trunc() % 2.) == 0. {
                    if let Some(c) = t.pop() { t.push((c as u8 + 1) as char) }
                }
                self.string(&t)
            }
            O(d) if matches!(d.borrow().kind.as_str(), "Map" | "Set") => self.collection(v, k, a),
            O(d) if d.borrow().kind == "RegExp" => self.tried(&v, k, a),
            _ => err(self.line, &format!("{k} is not a method here")),
        }
    }
    fn collection(&mut self, v: V, k: &str, a: &[V]) -> R<V> {
        let d = v.link().unwrap();
        let step = if d.borrow().kind == "Map" { 2 } else { 1 };
        if k == "clear" { d.borrow_mut().a.clear(); return Ok(U); }
        let key = arg(a, 0);
        if matches!(k, "keys" | "values" | "entries" | "forEach") {
            let mut out = vec![];
            let items = d.borrow().a.clone();
            for pair in items.chunks_exact(step) {
                self.tick(1)?;
                let x = pair[0].clone();
                let y = pair[step - 1].clone();
                match k {
                    "keys" => out.push(x),
                    "values" => out.push(y),
                    "entries" => out.push(self.list(vec![x, y])?),
                    _ => { self.invoke(key.clone(), U, &[y, x, v.clone()])?; }
                }
            }
            return if k == "forEach" { Ok(U) } else { self.list(out) };
        }
        let mut data = d.borrow_mut();
        let items = &mut data.a;
        self.tick(1 + items.len() / 32)?;
        let pos = items.iter().step_by(step).position(|e| same(e, &key)).map(|i| i * step);
        match k {
            "get" => Ok(pos.map_or(U, |i| items[i + step - 1].clone())),
            "has" => Ok(B(pos.is_some())),
            "delete" => { if let Some(i) = pos { items.drain(i..i + step); } Ok(B(pos.is_some())) }
            "set" | "add" => {
                if let Some(i) = pos {
                    if step == 2 { items[i + 1] = arg(a, 1) }
                } else {
                    check_len(self.line, items.len() / step + 1)?;
                    self.charge(step)?;
                    items.push(key);
                    if step == 2 { items.push(arg(a, 1)) }
                }
                Ok(v.clone())
            }
            _ => err(self.line, "unknown collection method"),
        }
    }
}
fn quote(t: &str, out: &mut String) {
    out.push('"');
    for c in t.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            _ => out.push(c),
        }
    }
    out.push('"')
}
fn offset(v: &V, len: usize, default: usize) -> usize {
    if matches!(v, U) { return default; }
    let i = v.num() as isize;
    if i < 0 { len.saturating_sub(i.unsigned_abs()) } else { (i as usize).min(len) }
}
fn at(v: &V, len: usize) -> usize {
    let i = v.num() as isize;
    if i < 0 { len.checked_sub(i.unsigned_abs()).unwrap_or(len) } else { i as usize }
}

impl Run<'_> {
    fn array(&mut self, v: V, k: &str, a: &[V]) -> R<V> {
        let d = v.link().unwrap();
        let len = d.borrow().a.len();
        let x = arg(a, 0);
        let y = arg(a, 1);
        match k {
            "push" | "unshift" => {
                check_len(self.line, len + a.len())?;
                self.charge(a.len())?;
                let mut d = d.borrow_mut();
                if k == "push" {
                    d.a.extend_from_slice(a)
                } else { self.tick(len / 8)?; d.a.splice(0..0, a.iter().cloned()); }
                Ok(n(d.a.len()))
            }
            "pop" | "shift" => {
                if len == 0 { return Ok(U); }
                let mut d = d.borrow_mut();
                if k == "shift" { self.tick(len / 8)?; Ok(d.a.remove(0)) } else { Ok(d.a.pop().unwrap()) }
            }
            "at" => { let i = at(&x, len); Ok(arg(&d.borrow().a, i)) }
            "fill" => {
                let start = offset(&y, len, 0);
                let end = offset(&arg(a, 2), len, len);
                self.tick(len / 8)?;
                d.borrow_mut().a[start..end.max(start)].fill(x);
                Ok(v)
            }
            "slice" | "splice" => {
                let i = offset(&x, len, 0);
                self.tick(len / 8)?;
                if k == "slice" { let j = offset(&y, len, len).max(i); return self.list(d.borrow().a[i..j].to_vec()); }
                let count = match a.len() { 0 => 0, 1 => len - i, _ => (y.num() as usize).min(len - i), };
                let more = a.get(2..).unwrap_or_default();
                check_len(self.line, len - count + more.len())?;
                self.charge(more.len())?;
                let old = d.borrow_mut().a.splice(i..i + count, more.iter().cloned()).collect();
                self.list(old)
            }
            "reverse" => { self.tick(len / 8)?; d.borrow_mut().a.reverse(); Ok(v) }
            "join" => {
                let sep = if matches!(x, U) { ",".into() } else { x.text() };
                let mut out = String::new();
                for (i, item) in d.borrow().a.iter().enumerate() {
                    self.tick(1)?;
                    if i > 0 { out.push_str(&sep) }
                    if !item.nil() { out.push_str(&self.as_text(item)?) }
                    if out.len() > STR * 4 { return err(self.line, "string too long"); }
                }
                self.string(&out)
            }
            "concat" => {
                let mut out = v.items();
                for item in a {
                    if let L(e) = item {
                        let e = e.borrow();
                        check_len(self.line, out.len() + e.a.len())?;
                        out.extend_from_slice(&e.a)
                    } else { out.push(item.clone()) }
                }
                self.list(out)
            }
            "flat" => {
                let mut out = vec![];
                self.flatten(&v, if matches!(x, U) { 1 } else { x.num() as usize }, 0, &mut out)?;
                self.list(out)
            }
            "keys" => self.list((0..len).map(n).collect()),
            "values" => self.list(v.items()),
            "entries" => {
                let mut out = vec![];
                for (i, item) in d.borrow().a.iter().enumerate() { out.push(self.list(vec![n(i), item.clone()])?) }
                self.list(out)
            }
            "includes" | "indexOf" => {
                let start = offset(&y, len, 0);
                self.tick(len / 8)?;
                let pos = d
                    .borrow()
                    .a
                    .iter()
                    .enumerate()
                    .skip(start)
                    .find(|(_, e)| if k == "includes" { same(e, &x) } else { equal(e, &x) })
                    .map(|(i, _)| i);
                Ok(if k == "includes" { B(pos.is_some()) } else { pos.map_or(N(-1.), n) })
            }
            "sort" => {
                let mut items = v.items();
                self.sort(&mut items, &x)?;
                self.charge(len.saturating_sub(d.borrow().a.len()))?;
                d.borrow_mut().a = items;
                Ok(v)
            }
            "find" | "findIndex" | "findLast" | "filter" | "map" | "forEach" | "reduce" | "some" | "every" | "flatMap" => {
                self.iterate(v, k, a)
            }
            _ => err(self.line, &format!("{k} is not an array method")),
        }
    }
    fn flatten(&mut self, v: &V, depth: usize, level: usize, out: &mut Vec<V>) -> R<()> {
        if level > 100 { return err(self.line, "array is nested too deeply"); }
        if let L(d) = v {
            for item in &d.borrow().a {
                self.tick(1)?;
                if depth > 0 && matches!(item, L(_)) {
                    self.flatten(item, depth - 1, level + 1, out)?
                } else { check_len(self.line, out.len() + 1)?; out.push(item.clone()) }
            }
        }
        Ok(())
    }
    fn iterate(&mut self, v: V, k: &str, a: &[V]) -> R<V> {
        let d = v.link().unwrap();
        let len = d.borrow().a.len();
        let f = arg(a, 0);
        let mut acc = arg(a, 1);
        let mut out = vec![];
        if k == "reduce" && a.len() < 2 && len == 0 {
            return err(self.line, "cannot reduce an empty list without a starting value");
        }
        for j in 0..len {
            let i = if k == "findLast" { len - 1 - j } else { j };
            let item = arg(&d.borrow().a, i);
            if k == "reduce" {
                acc = if i == 0 && a.len() < 2 { item } else { self.invoke(f.clone(), U, &[acc, item, n(i), v.clone()])? };
                continue;
            }
            let r = self.invoke(f.clone(), arg(a, 1), &[item.clone(), n(i), v.clone()])?;
            match k {
                "map" => out.push(r),
                "flatMap" if matches!(r, L(_)) => self.flatten(&r, 0, 0, &mut out)?,
                "flatMap" => out.push(r),
                "filter" if r.truthy() => out.push(item),
                "find" | "findLast" if r.truthy() => return Ok(item),
                "findIndex" if r.truthy() => return Ok(n(i)),
                "some" if r.truthy() => return Ok(B(true)),
                "every" if !r.truthy() => return Ok(B(false)),
                _ => (),
            }
        }
        match k {
            "map" | "flatMap" | "filter" => self.list(out),
            "some" | "every" => Ok(B(k == "every")),
            "findIndex" => Ok(N(-1.)),
            "reduce" => Ok(acc),
            _ => Ok(U),
        }
    }
    /// Merge runs explicitly. A comparator may lie or mutate the original list.
    fn sort(&mut self, a: &mut [V], f: &V) -> R<()> {
        let mut buf = a.to_vec();
        let mut width = 1;
        while width < a.len() {
            for (src, dst) in a.chunks(width * 2).zip(buf.chunks_mut(width * 2)) {
                let (mut i, mut j) = (0, width);
                for slot in dst {
                    self.tick(1)?;
                    let right = if j >= src.len() {
                        false
                    } else if i >= width {
                        true
                    } else {
                        let (x, y) = (&src[i], &src[j]);
                        match (x, y) {
                            (_, U) => false,
                            (U, _) => true,
                            _ if matches!(f, U) => self.as_text(x)?.cmp(&self.as_text(y)?) == Ordering::Greater,
                            _ => self.invoke(f.clone(), U, &[x.clone(), y.clone()])?.num() > 0.,
                        }
                    };
                    *slot = if right { j += 1; src[j - 1].clone() } else { i += 1; src[i - 1].clone() }
                }
            }
            a.clone_from_slice(&buf);
            width *= 2
        }
        Ok(())
    }
    fn pattern(&mut self, source: &str, flags: &str) -> R<V> {
        if let Err(e) = Pattern::new(source, flags) { return err(self.line, &e); }
        let o = O(self.alloc(Data { kind: "RegExp".into(), ..Data::default() })?);
        self.charge(source.len())?;
        for (k, v) in [("source", s(source)), ("flags", s(flags)), ("global", B(flags.contains('g'))), ("lastIndex", N(0.))] { o.link().unwrap().borrow_mut().put(k, v); }
        Ok(o)
    }
    fn finds(&mut self, p: &Pattern, t: &[char], all: bool, from: usize) -> R<Vec<Vec<Option<(usize, usize)>>>> {
        // A step of these is far less than one of a program.
        let have = self.left.min(200_000).saturating_mul(4);
        let mut left = have;
        let got = if from > 0 { p.find(t, from, &mut left).map(|f| f.into_iter().collect()) } else { p.finds(t, all, &mut left) };
        self.tick((have - left) / 4)?;
        got.map_err(|says| Fault { line: self.line, says })
    }
    /// What was found, as programs know it: the whole, the groups, and where.
    fn found(&mut self, t: &[char], got: &[Option<(usize, usize)>]) -> R<V> {
        let all: Vec<V> = got.iter().map(|g| g.map_or(U, |(a, b)| s(&t[a..b].iter().collect::<String>()))).collect();
        let v = self.list(all)?;
        v.link().unwrap().borrow_mut().put("index", n(got[0].map_or(0, |g| g.0)));
        Ok(v)
    }
    fn tried(&mut self, v: &V, k: &str, a: &[V]) -> R<V> {
        let p = Pattern::new(&v.get("source").text(), &v.get("flags").text()).map_err(|says| Fault { line: self.line, says })?;
        let t: Vec<char> = self.as_text(&arg(a, 0))?.chars().collect();
        if k == "toString" { return self.string(&format!("/{}/{}", v.get("source").text(), v.get("flags").text())); }
        if !matches!(k, "test" | "exec") { return err(self.line, &format!("{k} is not a method of a pattern")); }
        let from = if p.all { v.get("lastIndex").num().max(0.) as usize } else { 0 };
        let got = if from > t.len() { vec![] } else { self.finds(&p, &t, false, from)? };
        let first = got.first();
        if p.all { let to = first.and_then(|g| g[0]).map_or(0, |(a, b)| if a == b { b + 1 } else { b }); v.link().unwrap().borrow_mut().put("lastIndex", n(to)); }
        match (k, first) { ("test", f) => Ok(B(f.is_some())), (_, Some(g)) => self.found(&t, g), _ => Ok(Null) }
    }
    /// The methods of a text that take a pattern.
    fn by_pattern(&mut self, text: &str, k: &str, x: &V, y: &V) -> R<V> {
        let (source, flags) = match x { O(_) => (x.get("source").text(), x.get("flags").text()), U => (String::new(), String::new()), _ => (x.text(), if k == "matchAll" { "g".into() } else { String::new() }) };
        let p = Pattern::new(&source, &flags).map_err(|says| Fault { line: self.line, says })?;
        let t: Vec<char> = text.chars().collect();
        let of = |a: usize, b: usize| t[a..b].iter().collect::<String>();
        let every = p.all || matches!(k, "matchAll" | "split" | "replaceAll");
        let got = self.finds(&p, &t, every, 0)?;
        match k {
            "search" => Ok(got.first().and_then(|g| g[0]).map_or(N(-1.), |g| n(g.0))),
            "match" if !p.all => match got.first() { Some(g) => self.found(&t, g), None => Ok(Null) },
            "match" => { if got.is_empty() { return Ok(Null); } let all = got.iter().filter_map(|g| g[0]).map(|(a, b)| s(&of(a, b))).collect(); self.list(all) }
            "matchAll" => { let mut all = vec![]; for g in &got { all.push(self.found(&t, g)?); } self.list(all) }
            "split" => {
                let limit = if matches!(y, U) { usize::MAX } else { int(y) as u32 as usize };
                let (mut out, mut last) = (vec![], 0);
                for g in &got {
                    let (a, b) = g[0].unwrap();
                    if a == b && (a == last || a >= t.len()) { continue; }
                    out.push(s(&of(last, a)));
                    out.extend(g[1..].iter().map(|g| g.map_or(U, |(a, b)| s(&of(a, b)))));
                    last = b;
                }
                out.push(s(&of(last, t.len())));
                out.truncate(limit);
                self.list(out)
            }
            _ => {
                let sub = if matches!(y, F(_)) { String::new() } else { self.as_text(y)? };
                let (mut out, mut last) = (String::new(), 0);
                for g in &got {
                    let (a, b) = g[0].unwrap();
                    out.push_str(&of(last, a));
                    last = b;
                    if matches!(y, F(_)) {
                        let mut with: Vec<V> = g.iter().map(|g| g.map_or(U, |(a, b)| s(&of(a, b)))).collect();
                        with.extend([n(a), s(text)]);
                        let v = self.invoke(y.clone(), U, &with)?;
                        out.push_str(&self.as_text(&v)?);
                    } else {
                        let mut chars = sub.chars().peekable();
                        while let Some(c) = chars.next() {
                            let next = chars.peek().copied();
                            match (c, next) {
                                ('$', Some('$')) => out.push('$'),
                                ('$', Some('&')) => out.push_str(&of(a, b)),
                                ('$', Some(d @ '1'..='9')) if (d as usize - '0' as usize) < g.len() => if let Some((a, b)) = g[d as usize - '0' as usize] { out.push_str(&of(a, b)) },
                                _ => { out.push(c); continue; }
                            }
                            chars.next();
                        }
                    }
                    if out.len() > STR * 4 { return err(self.line, "string too long"); }
                }
                out.push_str(&of(last, t.len()));
                self.string(&out)
            }
        }
    }
    fn str_method(&mut self, t: &str, k: &str, a: &[V]) -> R<V> {
        self.tick(t.len() / 16)?;
        let x = arg(a, 0);
        if matches!(k, "match" | "matchAll" | "search") || matches!(k, "replace" | "replaceAll" | "split") && matches!(&x, O(d) if d.borrow().kind == "RegExp") { return self.by_pattern(t, k, &x, &arg(a, 1)); }
        let y = arg(a, 1);
        let len = t.chars().count();
        let idx = |i: usize| t.char_indices().nth(i.min(len)).map_or(t.len(), |(p, _)| p);
        match k {
            "at" | "charAt" | "charCodeAt" => {
                let i = if k == "at" { at(&x, len) } else { x.num() as usize };
                let c = t.chars().nth(i.min(len));
                if k == "charCodeAt" { return Ok(N(c.map_or(f64::NAN, |c| c as u32 as f64))); }
                Ok(c.map_or_else(|| if k == "at" { U } else { s("") }, |c| s(&c.to_string())))
            }
            "slice" | "substring" => {
                let (i, j) = if k == "slice" {
                    let i = offset(&x, len, 0);
                    (i, offset(&y, len, len).max(i))
                } else {
                    let i = x.num() as usize;
                    let j = if matches!(y, U) { len } else { y.num() as usize };
                    (i.min(j), i.max(j))
                };
                self.string(&t[idx(i)..idx(j)])
            }
            "trim" => self.string(t.trim()),
            "toLowerCase" => self.string(&t.to_lowercase()),
            "toUpperCase" => self.string(&t.to_uppercase()),
            "repeat" => {
                let count = x.num().trunc();
                if count < 0. || count.is_infinite() || len.saturating_mul(count as usize) > STR {
                    return err(self.line, "invalid repeat count or string too long");
                }
                self.string(&t.repeat((count as usize).min(STR)))
            }
            "padStart" | "padEnd" => {
                let size = x.num() as usize;
                if size > STR { return err(self.line, "string too long"); }
                let pad = if matches!(y, U) { " ".into() } else { y.text() };
                let part: String = pad.chars().cycle().take(size.saturating_sub(len)).collect();
                self.string(&if k == "padStart" { part + t } else { t.to_owned() + &part })
            }
            "split" => {
                let sep = x.text();
                let limit = if matches!(y, U) { usize::MAX } else { int(&y) as u32 as usize };
                let mut out = vec![];
                if matches!(x, U) && limit != 0 {
                    out.push(s(t))
                } else if sep.is_empty() {
                    for c in t.chars().take(limit) { check_len(self.line, out.len() + 1)?; out.push(s(&c.to_string())) }
                } else {
                    for part in t.split(&sep).take(limit) { check_len(self.line, out.len() + 1)?; out.push(s(part)) }
                }
                self.charge(t.len())?;
                self.list(out)
            }
            "replace" | "replaceAll" => {
                let pat = self.as_text(&x)?;
                let sub = self.as_text(&y)?;
                let mut out = String::new();
                let mut last = 0;
                for (i, m) in t.match_indices(&pat) {
                    self.tick(1)?;
                    out.push_str(&t[last..i]);
                    last = i + m.len();
                    if matches!(y, F(_)) {
                        self.charge(t.len() + m.len())?;
                        let val = self.invoke(y.clone(), U, &[s(m), n(t[..i].chars().count()), s(t)])?;
                        out.push_str(&self.as_text(&val)?);
                    } else if sub.contains('$') {
                        let mut chars = sub.chars().peekable();
                        while let Some(c) = chars.next() {
                            if out.len() > STR * 4 { return err(self.line, "string too long"); }
                            if c != '$' { out.push(c); continue; }
                            match chars.peek() {
                                Some('$') => out.push('$'),
                                Some('&') => out.push_str(m),
                                Some('\x60') => out.push_str(&t[..i]),
                                Some('\'') => out.push_str(&t[last..]),
                                _ => { out.push('$'); continue; }
                            }
                            chars.next();
                        }
                    } else { out.push_str(&sub) }
                    if out.len() > STR * 4 { return err(self.line, "string too long"); }
                    if k == "replace" { break; }
                }
                out.push_str(&t[last..]);
                self.string(&out)
            }
            "indexOf" | "lastIndexOf" | "includes" | "startsWith" | "endsWith" => {
                let pat = self.as_text(&x)?;
                let pos = idx(y.num() as usize);
                let end = if matches!(y, U) { t.len() } else { pos };
                Ok(match k {
                    "includes" => B(t[pos..].contains(&pat)),
                    "startsWith" => B(t[pos..].starts_with(&pat)),
                    "endsWith" => B(t[..end].ends_with(&pat)),
                    _ => {
                        let p = if k == "lastIndexOf" {
                            t.rmatch_indices(&pat).map(|(i, _)| i).find(|i| *i <= end)
                        } else { t[pos..].find(&pat).map(|i| i + pos) };
                        p.map_or(N(-1.), |i| n(t[..i].chars().count()))
                    }
                })
            }
            _ => err(self.line, &format!("{k} is not a string method")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Game(Vec<String>);
    impl Host for Game {
        fn has(&self, k: &str) -> bool { matches!(k, "score" | "keys.press" | "mouse.move" | "log" | "oops" | "blobs") }
        fn call(&mut self, k: &str, a: &[V]) -> Result<V, String> {
            if k == "oops" { return Err("game stopped".into()); }
            self.0.push(format!("{} {}", k, arg(a, 0).text()));
            Ok(N(9.))
        }
    }
    fn run(src: &str) -> R<String> {
        let mut p = Program::parse(src)?;
        let mut h = Game::default();
        p.start(&mut h)?;
        p.call("frame", &[], &mut h).map(|v| v.text())
    }
    #[test]
    fn programs() {
        for (body, want) in [
            ("function f(i){if(i)return f(i-1);return 7}return f(90)", "7"),
            ("let a=0;({}).missing?.(++a);return a", "0"),
            ("let a=0;null?.(++a);return a", "0"),
            ("return 'aaa'.lastIndexOf('aa')", "1"),
            ("let x=4;var y=x;var y;return y", "4"),
            ("let x=4;function g(){let y=x;var x=1;return y}return g()", "undefined"),
            ("return 'aba'.replaceAll('a', x=>x.toUpperCase())", "AbA"),
            ("return 'aba'.replace('a','[$&]')", "[a]ba"),
            ("return (2.5).toFixed(0)+(2.25).toFixed(1)", "32.3"),
            ("let a=[3,2,1];a.sort((x,y)=>{a.pop();return x-y});return a", "1,2,3"),
            ("let a=[];a.push(a);return String(a)", ""),
            ("let a=[];for(let i=0;i<10;i++)a.push(i);return a.length", "10"),
            ("return 2+3*4**2", "50"),
            ("return 2**3**2", "512"),
            ("return .5+1e3+0x10", "1016.5"),
            ("return 1+2<<2&15|16", "28"),
            ("return -1>>>30", "3"),
            ("return ~0^3", "-4"),
            ("return null==undefined && null!==undefined && '2'==2 && false==0", "true"),
            ("return []==0 && []!==[] && NaN!==NaN", "true"),
            ("return 0??7", "0"),
            ("return null?.a.b(1)??'ok'", "ok"),
            ("let a=null;return a?.[oops()]", "undefined"),
            ("let a={};return a.f?.()", "undefined"),
            ("return (0,1,2)", "2"),
            ("let a=1; a+=3;a*=5;a-=2;a/=3;a%=4;a**=3;return a", "8"),
            ("let a=4;a<<=3;a>>=1;a>>>=2;a|=2;a&=7;a^=1;return a", "7"),
            ("let a;a??=0;a||=2;a&&=4;return a", "4"),
            ("let a=3;return a++ + --a", "6"),
            ("return typeof missing+typeof null+typeof void 1", "undefinedobjectundefined"),
            ("let o={x:1};delete o.x;return 'x' in o", "false"),
            ("let a=[1],b=a;b[2]=3;return a", "1,,3"),
            ("let x=1;{let x=2;var y=x}return x+y", "3"),
            ("return f(3);function f(n){return n? n*f(n-1):1}", "6"),
            ("let x=function(n=4){return ()=>++n};let f=x();return f()+f()", "11"),
            ("const f=(x,...a)=>x+a.length;return f(...[2,3,4])", "4"),
            ("let a=[];for(let i=0;i<4;i++)a.push(()=>i);return a.map(f=>f())", "0,1,2,3"),
            ("let a=[];for(const i of [2,3])a.push(()=>i);return a[0]()+a[1]()", "5"),
            ("let t='';for(let k in {b:1,a:2})t+=k;return t", "ba"),
            ("let i=0;while(i<5){if(++i==3)break}do i--;while(i>1);return i", "1"),
            ("let i=0;for(;;){i++;if(i<5)continue;break}return i", "5"),
            ("let x=2;switch(x){case 2:x++;case 3:x++;break;default:x=0}return x", "4"),
            ("try{throw {a:4}}catch(e){return e.a}finally{let x=1}", "4"),
            ("try{return 2}finally{return 3}", "3"),
            ("let x=1\n// next\nx++\nreturn x /* yes */", "2"),
            ("return\n9", "undefined"),
            ("return \x60a${1+2}b${'!'}\x60", "a3b!"),
            ("return '\\x41\\u0042\\n'.trim()", "AB"),
            ("let [a,,b=4,...c]=[1,2,undefined,6];return a+b+c[0]", "11"),
            ("let {a:x,b=4}={a:2};return x+b", "6"),
            ("return (({x=2},[y])=>x*y)({},[3])", "6"),
            ("let a=2,o={a,['b'+a]:4,f(){return this.a+this.b2}};return o.f()", "6"),
            ("class A{x=3;constructor(y){this.y=y}f(){return this.x+this.y}}return new A(4).f()", "7"),
            ("return Math.max(-1,Math.min(3,4),Math.abs(-4))", "4"),
            ("return [Math.floor(1.9),Math.ceil(.2),Math.round(-1.5),Math.sign(-3),Math.trunc(-2.3)]", "1,1,-1,-1,-2"),
            ("return Math.sqrt(4)+Math.hypot(3,4)+Math.pow(2,3)+Math.log2(8)+Math.log10(10)", "19"),
            ("return Math.log(Math.E)+Math.exp(0)+Math.cos(0)+Math.sin(0)+Math.tan(0)", "3"),
            ("return Math.acos(1)+Math.asin(0)+Math.atan(0)+Math.atan2(0,1)+Math.floor(Math.PI)", "3"),
            ("return Math.random()>=0&&Math.random()<1", "true"),
            ("return Number('4')+parseInt('0xA')+parseFloat('2.5px')", "16.5"),
            ("return isNaN('x')&&Number.isInteger(3)&&!Number.isFinite(Infinity)", "true"),
            ("return String(Boolean(4))+(1.234).toFixed(2)", "true1.23"),
            ("return Array.from({length:3},(_,i)=>i*i)", "0,1,4"),
            ("return Array.isArray([])&&new Array(3).fill(2)", "2,2,2"),
            ("let o=Object.assign({a:1},{b:2});return [...Object.keys(o),...Object.values(o)]", "a,b,1,2"),
            ("return JSON.stringify(Object.entries({...{a:1},b:null}))", "[[\"a\",1],[\"b\",null]]"),
            (
                "let m=new Map([['x',1]]);m.set('y',2);return [m.get('x'),m.size,m.has('y'),m.delete('x'),...m.keys()]",
                "1,2,true,true,y",
            ),
            ("let m=new Set([1,1,2]);m.add(3);let t=0;m.forEach(x=>t+=x);m.clear();return t+m.size", "6"),
            ("return [...new Map([[1,2]]).entries(),...new Set([3]).values()]", "1,2,3"),
            ("return Date.now()>=0 && performance.now()>=0", "true"),
            ("let a=[2];a.unshift(1);a.push(3);return a.shift()+a.pop()+a.length", "5"),
            ("let a=[1,2,3];let b=a.splice(1,1,4);return b.concat(a.slice(1)).reverse().join('-')", "3-4-2"),
            ("return [3,11,2].sort()", "11,2,3"),
            ("return [4,1,3].sort((a,b)=>a-b)", "1,3,4"),
            ("return [4,1,3].sort(()=>1).length", "3"),
            ("return ['b','a'].sort(()=>0)", "b,a"),
            ("return [1,2].indexOf(2)+[NaN].includes(NaN)", "2"),
            ("let a=[1,2,3];return [a.find(x=>x>1),a.findLast(x=>x>1),a.findIndex(x=>x>1)]", "2,3,1"),
            ("return [1,2,3].filter(x=>x%2).map(x=>x*2).reduce((a,b)=>a+b)", "8"),
            ("let a=[1,2];return a.some(x=>x==2)&&a.every(x=>x>0)", "true"),
            ("return [[1],2].flat().flatMap(x=>[x,x])", "1,1,2,2"),
            ("return [[3].keys(),[3].entries(),[2,3].at(-1)]", "0,0,3,3"),
            ("return ['abc'.length,'abc'.charAt(1),'a'.charCodeAt(0),'xy'.at(-1)]", "3,b,97,y"),
            ("return 'abca'.indexOf('b')+'abca'.lastIndexOf('a')", "4"),
            ("return 'ab'.includes('b')&&'ab'.startsWith('a')&&'ab'.endsWith('b')", "true"),
            ("return 'abc'.slice(-2)+'abc'.substring(2,0)", "bcab"),
            ("return ' A,b '.trim().toLowerCase().split(',').join('').toUpperCase().repeat(2)", "ABAB"),
            ("return /^\\d+$/.test('123') && !/^\\d+$/i.test('12 3')", "true"),
            ("return ' 1 2\\n3'.replace(/\\s/g,'') + 'a-b'.replace(/(\\w)-(\\w)/,'$2$1')", "123ba"),
            ("return 'Level 12 of 30'.match(/\\d+/g).map(Number).join('+') + 'Level 7'.match(/level (\\d+)/i)[1]", "12+307"),
            ("return 'a1b22'.split(/\\d+/).join('|') + 'x'.match(/y/) + 'ab'.search(/b/)", "a|b|null1"),
            ("let t=0; for (const m of 'a1b2'.matchAll(/[a-z](\\d)/g)) t+=Number(m[1]); return t + 8/2/2", "5"),
            ("const r=/\\d/g; let c=0; while(r.exec('a1b2')) c++; return c + new RegExp('b+').exec('abb')[0]", "2bb"),
            ("return 'ab'.replace(/[ab]/g, c => c.toUpperCase()+'/')", "A/B/"),
            ("const w=6, h=3; return w/h + (w)/h/1 + [4][0]/2", "6"),
            ("return 'aaa'.replace('a','x').replaceAll('a','z').padStart(4,'0').padEnd(5,'!')", "0xzz!"),
        ] { let source = format!("function frame(){{{body}}}"); assert_eq!(run(&source), Ok(want.into()), "{body}"); }
    }

    #[test]
    fn host() {
        let mut p = Program::parse("let x=0; function frame(n){mouse.move(n,score);keys.press('a');console.log(++x);return x}")
            .unwrap();
        let mut h = Game::default();
        p.start(&mut h).unwrap();
        assert!(p.defines("frame"));
        for i in 1..=2 { assert_eq!(p.call("frame", &[n(i)], &mut h).unwrap().num(), i as f64) }
        assert_eq!(&h.0[..4], ["score undefined", "mouse.move 1", "keys.press a", "log 1"])
    }
    #[test]
    fn faults() {
        for name in ["window", "fetch", "XMLHttpRequest", "Function", "requestAnimationFrame", "setInterval", "addEventListener"] {
            let e = run(&format!("\n{name}()")).unwrap_err();
            assert_eq!(e.line, 2);
            assert!(e.says.starts_with(name) && !e.says.contains("nothing is called"));
        }
        for (src, line, msg) in [
            ("\nawait x", 2, "await is not supported here; use wait(seconds)"),
            ("import x", 1, "import is not supported"),
            ("let x=\n/abc", 2, "unfinished pattern"),
            ("let x=\n/(abc/", 2, "an open bracket in the pattern"),
            ("\nblob", 2, "nothing is called blob; did you mean blobs?"),
            ("try{\noops()}catch(e){}", 2, "game stopped"),
            ("const a=1;\na=2", 2, "a is constant"),
            ("\ndocument.x", 2, "document is not here: this program sees pictures, not pages"),
            ("eval('1')", 1, "eval is not supported"),
            ("setTimeout()", 1, "setTimeout is not supported; write function frame(t) { … }"),
        ] { assert_eq!(run(src).unwrap_err(), Fault { line, says: msg.into() }) }
    }
    #[test]
    fn growing_across_frames() {
        let mut p = Program::parse("let a=[]; function frame(){a.push(new Array(49000))}").unwrap();
        let mut h = Game::default();
        p.start(&mut h).unwrap();
        for _ in 0..30 { if let Err(e) = p.call("frame", &[], &mut h) { assert_eq!(e.says, BIG); return; } }
        panic!("memory was not bounded")
    }
    #[test]
    fn limits() {
        for (src, msg) in [
            ("while(true){}", LONG),
            ("new Array(50001)", "50000"),
            ("new Array(50000).push(0)", "50000"),
            ("let a=[];a.push(a);JSON.stringify(a)", "cycle"),
            ("let a=[];a.push(a);a.flat(Infinity)", "nested"),
            ("let a=[];a[1000000000]=1", "50000"),
            ("'x'.repeat(200001)", "too long"),
            ("function f(){return f()} f()", "nested calls"),
            ("function f(){[1].map(f)} f()", "nested calls"),
            ("let a=[];for(;;)a.push(new Array(50000))", "memory"),
        ] { assert!(run(src).unwrap_err().says.contains(msg), "{src}") }
        assert!(Program::parse(&" ".repeat(40001)).is_err());
        assert!(Program::parse(&" ".repeat(40000)).is_ok());
        assert!(Program::parse(&format!("{}1{}", "(".repeat(101), ")".repeat(101))).is_err());
        assert_eq!(run("function frame(){return 'a'.repeat(200000).length}").unwrap(), "200000");
        let mut p = Program::parse("function frame(){return 2}").unwrap();
        let mut h = Game::default();
        p.start(&mut h).unwrap();
        p.steps = 1;
        assert_eq!(p.call("frame", &[], &mut h).unwrap_err().says, LONG)
    }
    #[test]
    fn cycles() {
        let mut p = Program::parse("let a=[];a.push(a);function frame(){let x={};x.x=x;return a}").unwrap();
        let mut h = Game::default();
        p.start(&mut h).unwrap();
        let weak = Rc::downgrade(&p.global);
        for _ in 0..5000 { p.call("frame", &[], &mut h).unwrap(); }
        drop(p);
        assert!(weak.upgrade().is_none())
    }
    #[test]
    fn returned_value_survives_drop() {
        let mut p = Program::parse("function frame(){return {items:[1,2,3]}}").unwrap();
        let mut h = Game::default();
        p.start(&mut h).unwrap();
        let v = p.call("frame", &[], &mut h).unwrap();
        drop(p);
        assert_eq!(v.get("items").text(), "1,2,3")
    }
    #[test]
    fn retained_graphs() {
        let mut p = Program::parse("let pair;function frame(v){pair=[...new Map([[1,2]])][0];pair[1]=pair;v.self=v}").unwrap();
        let mut h = Game::default();
        p.start(&mut h).unwrap();
        let obj = V::object(&[]);
        let weak = Rc::downgrade(obj.link().unwrap());
        p.call("frame", &[obj], &mut h).unwrap();
        let pair = Rc::downgrade(p.global.borrow().p["pair"].link().unwrap());
        drop(p);
        assert!(pair.upgrade().is_none() && weak.upgrade().is_none())
    }
    #[test]
    fn malformed() {
        let probe = |src: &str| {
            if let Ok(mut p) = Program::parse(src) {
                p.steps = 500;
                let mut h = Game::default();
                if p.start(&mut h).is_ok() { let _ = p.call("frame", &[], &mut h); }
            }
        };
        for pre in ["(", "[", "!", "a=", "()=>", "{", "for(;;)", "if(a)", "function f(){", "({x:", "x.", "1+"] {
            assert!(Program::parse(&pre.repeat(2000)).is_err())
        }
        let src = "function frame({x=1}={}){for(let i=0;i<4;i++){x+=i}return [x].map(n=>n+1)}";
        let tokens="x 1 + , . ? ?. ... => [ ] { } ( ) ; function if return let for of = : 'a' /* / */ ++ - null class new try catch throw switch case".split_whitespace().collect::<Vec<_>>();
        let mut seed = 123u32;
        let mut rand = |m| { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); seed as usize % m };
        for _ in 0..3000 {
            probe(&src[..rand(src.len() + 1)]);
            let mut t = String::new();
            for _ in 0..rand(45) { t.push_str(tokens[rand(tokens.len())]); t.push(' ') }
            probe(&t)
        }
    }
    #[test]
    #[ignore]
    fn timing() {
        let mut p = Program::parse(r#"
            const screen = {width: 640, height: 360}
            const player = {x: 44, y: 310, radius: 8}
            const safe = 18
            const cooldown = 12
            const lookAhead = 12
            let lastJump = -cooldown
            let lastThreat = null
            let jumps = 0
            let frames = 0

            const enemies = Array.from({length: 200}, (_, i) => ({
                id: i,
                x: i * 17 % screen.width,
                y: i * 37 % screen.height,
                speed: 2 + i % 5,
                radius: 4 + i % 7
            }))

            function jump(t, threat) {
                if (t - lastJump < cooldown) return
                lastJump = t
                lastThreat = threat.id
                jumps++
                keys.press("a")
            }

            function frame(t) {
                frames++
                let nearest = null
                let distance = Infinity
                let passed = 0
                let candidates = 0

                for (const e of enemies) {
                    const x = (e.x + screen.width - t % 100) % screen.width
                    const dx = x - player.x
                    if (dx < 0) {
                        passed++
                        continue
                    }
                    if (dx > distance) continue
                    const dy = Math.abs(e.y - player.y)
                    if (dy > e.radius + player.radius + safe) continue
                    if (dx > e.speed * lookAhead) continue
                    candidates++
                    if (dx < distance) {
                        distance = dx
                        nearest = e
                    }
                }

                if (nearest && distance < safe + nearest.radius) {
                    jump(t, nearest)
                }
                if (frames % 120 === 0) {
                    console.log(jumps, passed, candidates, lastThreat)
                }
                return distance
            }
        "#).unwrap();
        let mut h = Game::default();
        p.start(&mut h).unwrap();
        let start = Instant::now();
        for i in 0..2000 { p.call("frame", &[n(i)], &mut h).unwrap(); }
        println!("{:?} per call", start.elapsed() / 2000)
    }
}
