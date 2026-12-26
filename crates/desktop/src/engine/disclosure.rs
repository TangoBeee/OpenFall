//! Filter only outbound data. Risk and verification use the original nodes.
use crate::engine::session::clip;

#[derive(Default)]
pub struct Disclosure {
    email: bool,
    phone: bool,
    card: bool,
    /// They want something worked out: plain numbers are what it is about.
    sums: bool,
    /// The numbers they said themselves, as digits only.
    own: Vec<String>,
}

/// Digits, and what stands between those of one number.
fn part(c: char) -> bool { c.is_ascii_digit() || " ()-.+".contains(c) }

/// How much of this is a date, such as 2027-01-12 or 12.01.2027.
fn date(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let (num, sep) = (|r: std::ops::Range<usize>| s.get(r).filter(|t| t.bytes().all(|c| c.is_ascii_digit())).and_then(|t| t.parse::<u32>().ok()), |i: usize| b.get(i).copied().filter(|c| b"-.".contains(c)));
    if b.get(10).is_some_and(u8::is_ascii_digit) { return None; }
    let (y, m, d) = if sep(4).is_some() && sep(4) == sep(7) { (num(0..4)?, num(5..7)?, num(8..10)?) }
        else if sep(2).is_some() && sep(2) == sep(5) { (num(6..10)?, num(3..5)?, num(0..2)?) }
        else { return None };
    ((1900..2100).contains(&y) && (1..=31).contains(&d) && (1..=31).contains(&m) && (m <= 12 || d <= 12)).then_some(10)
}

/// Figures that are nobody's number: the lines of a file or the days of a month, years, a fraction,
/// or a sum of money.
fn figures(group: &str, before: &str, after: &str) -> bool {
    let parts: Vec<&str> = group.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).collect();
    let rises = |by: std::ops::RangeInclusive<u32>| parts.iter().all(|p| p.len() < 5 && (p.len() == 1 || !p.starts_with('0')))
        && parts.windows(2).all(|w| w[0].parse::<u32>().ok().zip(w[1].parse::<u32>().ok()).is_some_and(|(a, b)| by.contains(&(b.wrapping_sub(a)))));
    if parts.len() > 2 && rises(1..=1) { return true; }
    if parts.len() > 1 && parts.iter().all(|p| p.len() == 4 && (p.starts_with("19") || p.starts_with("20"))) && rises(0..=99) { return true; }
    let dots = group.bytes().filter(|c| !c.is_ascii_digit()).all(|c| c == b'.');
    if dots && parts.len() == 2 && parts[0].len() < 13 && (parts[0].len() < 4 || parts[1].len() < 3) { return true; }
    let money = |s: &str| ["$", "€", "£", "¥", "₹", "₩", "₫", "฿", "₺", "₽", "₴", "₦", "₱", "rs", "rs.", "rp", "inr", "usd", "eur", "gbp", "jpy", "kr", "zł", "aed", "chf"].contains(&s);
    let (last, next) = (before.trim_end().rsplit(char::is_whitespace).next().unwrap_or_default().to_lowercase(), after.trim_start().split(char::is_whitespace).next().unwrap_or_default().to_lowercase());
    dots && (money(&last) || last.chars().last().is_some_and(|c| money(&c.to_string())) || money(next.trim_end_matches([',', '.', ';', ')'])))
}

impl Disclosure {
    pub fn new(request: &str) -> Self {
        let r = request.to_lowercase();
        Self {
            email: r.contains("email") || r.contains("e-mail") || r.contains('@'),
            phone: r.contains("phone") || r.contains("mobile"),
            card: r.contains("card number"),
            sums: ["calculat", "comput", "work out", " sum", "sum of", "total", "average", "multipl", "divid", " times ", " plus ", " minus ", "percent", "formula", "square root", "how much is", "add up"].iter().any(|w| r.contains(w)),
            own: r.split(|c| !part(c)).map(|g| g.chars().filter(char::is_ascii_digit).collect::<String>()).filter(|d| d.len() > 6).collect(),
        }
    }

    /// Anything the person said themselves the model has read already.
    fn own(&self, digits: &str) -> bool {
        self.own.iter().any(|o| o == digits || digits.len() > o.len() && digits.len() < o.len() + 4 && digits.ends_with(o.as_str()) || o.len() > digits.len() && o.len() < digits.len() + 4 && o.ends_with(digits))
    }

    pub fn mask(&self, input: &str) -> String {
        let mut text = String::new();
        for part in input.split_inclusive(char::is_whitespace) {
            if !self.email && part.contains('@') {
                text.push_str("[email]");
                text.push_str(&part[part.trim_end().len()..]);
            } else {
                text.push_str(part);
            }
        }
        let mut rest = text.as_str();
        let mut out = String::new();
        while let Some(i) = rest.find(|c: char| c.is_ascii_digit()) {
            out.push_str(&rest[..i]);
            rest = &rest[i..];
            if let Some(n) = date(rest) {
                out.push_str(&rest[..n]);
                rest = &rest[n..];
                continue;
            }
            let end = rest.find(|c: char| !part(c)).unwrap_or(rest.len());
            let group = rest[..end].trim_end_matches(|c: char| !c.is_ascii_digit());
            let digits: String = group.chars().filter(char::is_ascii_digit).collect();
            let plain = digits.len() < 7 || self.own(&digits) || figures(group, &out, &rest[group.len()..])
                || self.sums && digits.len() < 13 && digits.len() == group.len() && !digits.starts_with('0') && !out.ends_with('+');
            out.push_str(if plain { group }
                else if digits.len() >= 13 && !self.card { "[number]" }
                else if digits.len() < 13 && !self.phone { "[phone]" }
                else { group });
            rest = &rest[group.len()..];
        }
        out.push_str(rest);
        out
    }

    pub fn history(text: &str) -> String {
        let lower = text.to_lowercase();
        if ["password", "passcode", "secret", "token", "api key", "otp", "pin ", "verification code", "type ", "fill "]
            .iter().any(|s| lower.contains(s)) {
            return "[private]".into();
        }
        clip(&Self::default().mask(&crate::providers::redact::scrub(text)), 240)
    }
}

#[test]
fn masks_by_category() {
    let s = "Contact a@example.org or +1 (234) 567-8901 card 4111-1111-1111-1111";
    let m = Disclosure::default().mask(s);
    assert_eq!(m, "Contact [email] or +[phone] card [number]");
    assert!(Disclosure::new("email").mask(s).contains("a@example.org"));
    assert!(!Disclosure::new("phone").mask(s).contains("4111"));
}

#[test]
fn hides_no_dates_or_figures() {
    let d = Disclosure::default();
    for s in ["Check-in 2027-01-12, 3 nights", "2026-12-24 02:00:52", "am 12.01.2027 um 10", "1 2 3 4 5 6 7 8 9 10 11 12", "98 99 100 101", "season 2025-2026", "2019 2020 2021",
        "0.3333333333", "1234567.89", "₹ 1234567", "Rp 1.234.567", "$1.234.567", "1.234.567 EUR", "1,234,567", "40,650,867"] {
        assert_eq!(d.mask(s), s);
    }
    for (s, m) in [("98765 43210", "[phone]"), ("9876543210", "[phone]"), ("080-1234-5678", "[phone]"), ("+91 2025 2026", "+[phone]"), ("123.456.7890", "[phone]"), ("0171.2345678", "[phone]"), ("192.168.100.100", "[phone]"),
        ("4111 1111 1111 1111", "[number]"), ("2027-01-123456", "[phone]"), ("1234 1235 1236 1237", "1234 1235 1236 1237"), ("0123 0124 0125 0126", "[number]"), ("2027-01-12 98765 43210", "2027-01-12 [phone]"), ("2027-13-45 1", "[phone]"), ("4111111111111111.0", "[number]")] {
        assert_eq!(d.mask(s), m);
    }
}

#[test]
fn what_they_said_themselves_is_shown() {
    let d = Disclosure::new("Fill in the form for Asha, number 98765 43210, two guests");
    assert_eq!(d.mask("Phone 9876543210"), "Phone 9876543210");
    assert_eq!(d.mask("+91 98765 43210"), "+91 98765 43210");
    assert_eq!(d.mask("9876543211"), "[phone]");
    assert_eq!(d.mask("4111111111111111"), "[number]");
    let d = Disclosure::new("Calculate 4567 times 8901");
    assert_eq!(d.mask("40650867"), "40650867");
    assert_eq!(Disclosure::new("What is the total on my card?").mask("4111111111111111"), "[number]");
    assert_eq!(d.mask("+40650867 and 040650867 and 4065 0867"), "+[phone] and [phone] and [phone]");
}
