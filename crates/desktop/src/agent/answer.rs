//! Questions that code answers at once and exactly, with no model: sums, measures, the clock and the
//! calendar. Only where every word of the question is understood.
use crate::net::live::{grouped, number, words, Here};
use chrono::{Datelike, NaiveDate, Weekday};

fn small(w: &str, of: &str) -> bool { of.split(' ').any(|o| o == w) }

/// The answer to a question of this kind.
pub fn known(text: &str, here: &Here) -> Option<String> {
    if text.len() > 160 { return None; }
    clock(text, here).or_else(|| measure(text, here)).or_else(|| sum(text, here)).or_else(|| chance(text))
}

const ASKING: &str = "what whats is are the a an tell me please can could you do does will would it be to hey so and now right current currently how hows much know give say work out calculate compute find equals equal of value exactly answer";

/// A number without a tail that means nothing: 352.5 and not 352.50000000001.
fn neat(n: f64, here: &Here) -> String {
    let lakhs = here.country == "in";
    if n != 0. && (n.abs() >= 1e15 || n.abs() < 1e-6) { return format!("{n:.6e}"); }
    let whole = n.abs().log10().floor().max(0.) as usize;
    let text = grouped(n, 10usize.saturating_sub(whole).min(if n.abs() >= 1. { 6 } else { 8 }), lakhs);
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
}
/// The same to four figures that count, for what was measured.
fn about(n: f64, here: &Here) -> String {
    if n == 0. { return "0".into(); }
    let by = 10f64.powi(3 - n.abs().log10().floor() as i32);
    neat(if n.abs() >= 1e4 { n.round() } else { (n * by).round() / by }, here)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum T { N(f64), Op(char), Open, Close, Percent, Root }

fn below_hundred(word: &str) -> Option<u32> {
    let i = "zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty thirty forty fifty sixty seventy eighty ninety"
        .split_whitespace().position(|w| w == word)? as u32;
    Some(if i < 20 { i } else { (i - 18) * 10 })
}

/// Read groups of up to three digits, in descending order of scale.
fn spoken(words: &[String]) -> Option<(f64, usize)> {
    let at = |i: usize| words.get(i).map_or("", String::as_str);
    if at(0) == "a" && at(1) == "dozen" { return Some((12., 2)); }
    let (mut i, mut total, mut limit) = (0, 0, u32::MAX);
    loop {
        let mut group = 0;
        if at(i + 1) == "hundred" {
            let hundreds = if at(i) == "a" { 1 } else { below_hundred(at(i)).filter(|n| (1..10).contains(n))? };
            group = hundreds * 100;
            i += 2;
            if at(i) == "and" { below_hundred(at(i + 1))?; i += 1; }
        }
        if let Some(n) = below_hundred(at(i)) {
            if n == 0 && (group > 0 || total > 0) { return None; }
            group += n;
            i += 1;
            if n >= 20 {
                if let Some(unit) = below_hundred(at(i)).filter(|n| (1..10).contains(n)) { group += unit; i += 1; }
            }
        } else if group == 0 {
            if at(i) != "a" || !matches!(at(i + 1), "million" | "thousand") { return None; }
            group = 1;
            i += 1;
        }
        let scale = |word: &str| match word { "million" => 1_000_000, "thousand" => 1000, _ => 1 };
        if at(i) == "point" {
            i += 1;
            let mut decimal = format!("{}.", total + group);
            while let Some(digit) = below_hundred(at(i)).filter(|n| *n < 10) {
                decimal.push(char::from_digit(digit, 10)?);
                i += 1;
            }
            if decimal.ends_with('.') { return None; }
            let by = if total == 0 { scale(at(i)) } else { 1 };
            return Some((decimal.parse::<f64>().ok()? * by as f64, i + usize::from(by > 1)));
        }
        let by = scale(at(i));
        if by >= limit { return None; }
        total += group * by;
        if by == 1 { break; }
        limit = by;
        i += 1;
        if at(i) == "and" { i += 1; }
        else if below_hundred(at(i)).is_none() && at(i) != "a" { break; }
    }
    Some((total as f64, i))
}

/// The signs of a sum, also where they are said: "15 percent of 80" and "12 times 7".
fn signs(text: &str) -> Option<Vec<T>> {
    let mut s = format!(" {} ", text.to_lowercase().replace(['’', '\''], ""));
    for (say, sign) in [("multiplied by", "*"), ("divided by", "/"), ("to the power of", "^"), ("raised to", "^"), ("square root of", "√"), ("sqrt", "√"), ("squared", "^ 2"), ("cubed", "^ 3"), ("per cent", "%"), ("percent", "%"), ("plus", "+"), ("minus", "-"), ("times", "*"), ("into", "*"), ("half of", "50 % of")] {
        s = s.replace(&format!(" {say} "), &format!(" {sign} ")).replace(&format!(" {say}?"), &format!(" {sign} "));
    }
    let s: String = s.chars().flat_map(|c| match c { '×' => vec!['*'], '÷' => vec!['/'], '−' | '–' => vec!['-'], '+' | '*' | '/' | '^' | '%' | '(' | ')' | '√' => vec![' ', c, ' '], '?' | '=' | '!' => vec![' '], c => vec![c] }).collect();
    // "5x3" and "5 - 3", but not "well-known".
    let mut parts: Vec<String> = vec![];
    for w in s.split_whitespace() {
        let digits = w.chars().any(|c| c.is_ascii_digit());
        if !digits {
            let w = w.trim_end_matches('.');
            if let Some((tens, unit)) = w.split_once('-').filter(|_| w != "-") {
                if below_hundred(tens)? < 20 || !(1..10).contains(&below_hundred(unit)?) { return None; }
                parts.extend([tens.to_string(), unit.to_string()]);
            } else { parts.push(w.to_string()); }
            continue;
        }
        let mut part = String::new();
        for c in w.chars() {
            if matches!(c, 'x' | '*' | '-' | '/') { if !part.is_empty() { parts.push(std::mem::take(&mut part)); } parts.push(c.to_string()); } else { part.push(c); }
        }
        if !part.is_empty() { parts.push(part); }
    }
    let parts: Vec<String> = parts.into_iter().map(|p| if p.starts_with(|c: char| c.is_ascii_digit()) { p.replace(',', "").trim_end_matches('.').to_string() } else { p }).collect();
    let (mut out, mut i) = (vec![], 0);
    while i < parts.len() {
        if let Some((n, took)) = number(&parts[i..]).or_else(|| spoken(&parts[i..])) { out.push(T::N(n)); i += took; continue; }
        out.push(match parts[i].as_str() {
            "+" => T::Op('+'), "-" => T::Op('-'), "*" | "x" => T::Op('*'), "/" => T::Op('/'), "^" => T::Op('^'), "%" => T::Percent, "(" => T::Open, ")" => T::Close, "√" => T::Root,
            // "Of" after a percentage is a sign of its own.
            "of" if out.last() == Some(&T::Percent) => T::Op('*'),
            "off" if out.last() == Some(&T::Percent) => T::Op('o'),
            w if out.is_empty() && small(w, ASKING) || i + 1 == parts.len() && small(w, "please now equals equal") => { i += 1; continue; }
            _ => return None,
        });
        i += 1;
    }
    Some(out)
}

struct Sum<'a> { t: &'a [T], at: usize }
impl Sum<'_> {
    fn peek(&self) -> Option<T> { self.t.get(self.at).copied() }
    fn take(&mut self, t: T) -> bool { let is = self.peek() == Some(t); self.at += usize::from(is); is }
    fn all(&mut self) -> Option<f64> {
        let mut left = self.part()?;
        while let Some(T::Op(op @ ('+' | '-'))) = self.peek() {
            self.at += 1;
            let from = self.at;
            let right = self.part()?;
            // "1500 + 18%": of what stands before it.
            let share = self.t[from..self.at].last() == Some(&T::Percent) && self.at - from == 2;
            let right = if share { left * right } else { right };
            left = if op == '+' { left + right } else { left - right };
        }
        Some(left)
    }
    fn part(&mut self) -> Option<f64> {
        let mut left = self.power()?;
        while let Some(T::Op(op @ ('*' | '/' | 'o'))) = self.peek() {
            self.at += 1;
            let right = self.power()?;
            left = match op { '*' => left * right, 'o' => right - left * right, _ if right == 0. => return None, _ => left / right };
        }
        Some(left)
    }
    fn power(&mut self) -> Option<f64> {
        if self.take(T::Op('-')) { return Some(-self.power()?); }
        let base = self.one()?;
        if self.take(T::Op('^')) { return Some(base.powf(self.power()?)); }
        Some(base)
    }
    fn one(&mut self) -> Option<f64> {
        let mut n = match self.peek()? {
            T::N(n) => { self.at += 1; n }
            T::Root => { self.at += 1; let n = self.one()?; if n < 0. { return None; } n.sqrt() }
            T::Open => { self.at += 1; let n = self.all()?; if !self.take(T::Close) { return None; } n }
            _ => return None,
        };
        while self.take(T::Percent) { n /= 100.; }
        Some(n)
    }
}

fn sum(text: &str, here: &Here) -> Option<String> {
    let t = signs(text)?;
    let ops = t.iter().filter(|t| matches!(t, T::Op(_) | T::Root)).count();
    let numbers = t.iter().filter(|t| matches!(t, T::N(_))).count();
    // "2026-12-24" and "5/6" said alone are a day and a score.
    if ops == 0 || numbers + usize::from(t.contains(&T::Root)) < 2 || t.iter().all(|t| matches!(t, T::N(n) if n.fract() == 0.) || matches!(t, T::Op('-'))) && ops == 2 { return None; }
    let mut s = Sum { t: &t, at: 0 };
    let n = s.all().filter(|n| n.is_finite() && s.at == t.len())?;
    let mut said = String::new();
    for (i, x) in t.iter().enumerate() {
        let open = matches!(t.get(i.wrapping_sub(1)), Some(T::Open | T::Root)) || i == 0;
        match x {
            T::N(n) => said.push_str(&neat(*n, here)),
            T::Percent => said.push('%'),
            T::Op('*') if matches!(t.get(i.wrapping_sub(1)), Some(T::Percent)) => said.push_str(" of "),
            T::Op('o') => said.push_str(" off "),
            T::Op('^') => said.push('^'),
            T::Op('-') if open => said.push('−'),
            T::Op(c) => said.push_str(&format!(" {} ", match c { '*' => '×', '/' => '÷', '-' => '−', c => *c })),
            T::Open => said.push('('), T::Close => said.push(')'), T::Root => said.push('√'),
        }
    }
    let result = neat(n, here);
    let exact = (n - n.round()).abs() < 1e-9 || result.split('.').nth(1).is_none_or(|p| p.len() < 6);
    Some(format!("{said} {} {result} 🧮", if exact { "=" } else { "≈" }))
}

/// What is measured, how it is written, how much of the first of its kind it is, and its names.
const UNITS: &[(char, &str, f64, &str)] = &[
    ('l', "m", 1., "m meter meters metre metres"), ('l', "km", 1e3, "km kms kilometer kilometers kilometre kilometres"), ('l', "cm", 0.01, "cm cms centimeter centimeters centimetre centimetres"), ('l', "mm", 1e-3, "mm millimeter millimeters millimetre millimetres"),
    ('l', "miles", 1609.344, "mile miles mi"), ('l', "yards", 0.9144, "yard yards yd"), ('l', "feet", 0.3048, "foot feet ft"), ('l', "inches", 0.0254, "inch inches"), ('l', "nautical miles", 1852., "nm"), ('l', "light years", 9.4607e15, "lightyear lightyears"),
    ('w', "kg", 1., "kg kgs kilo kilos kilogram kilograms"), ('w', "g", 1e-3, "g gram grams gm gms"), ('w', "mg", 1e-6, "mg milligram milligrams"), ('w', "pounds", 0.45359237, "pound pounds lb lbs"), ('w', "ounces", 0.028349523, "ounce ounces oz"), ('w', "tonnes", 1e3, "tonne tonnes ton tons"), ('w', "stone", 6.35029318, "stone stones"),
    ('v', "litres", 1., "l liter liters litre litres"), ('v', "ml", 1e-3, "ml millilitre millilitres milliliter milliliters"), ('v', "gallons", 3.785411784, "gallon gallons gal"), ('v', "cups", 0.2365882365, "cup cups"), ('v', "tablespoons", 0.01478676478, "tablespoon tablespoons tbsp"), ('v', "teaspoons", 0.00492892159, "teaspoon teaspoons tsp"), ('v', "pints", 0.473176473, "pint pints"), ('v', "fluid ounces", 0.0295735296, "floz"),
    ('a', "m²", 1., "sqm"), ('a', "sq ft", 0.09290304, "sqft"), ('a', "acres", 4046.8564224, "acre acres"), ('a', "hectares", 1e4, "hectare hectares ha"), ('a', "km²", 1e6, "sqkm"), ('a', "sq miles", 2589988.110336, "sqmi"), ('a', "sq yards", 0.83612736, "sqyd"),
    ('s', "km/h", 1., "kmh kph kmph"), ('s', "mph", 1.609344, "mph"), ('s', "m/s", 3.6, "mps"), ('s', "knots", 1.852, "knot knots"),
    ('t', "seconds", 1., "second seconds sec secs"), ('t', "minutes", 60., "minute minutes min mins"), ('t', "hours", 3600., "hour hours hr hrs"), ('t', "days", 86400., "day days"), ('t', "weeks", 604800., "week weeks"), ('t', "years", 31557600., "year years"),
    ('d', "MB", 1., "mb megabyte megabytes"), ('d', "KB", 1e-3, "kb kilobyte kilobytes"), ('d', "GB", 1e3, "gb gigabyte gigabytes"), ('d', "TB", 1e6, "tb terabyte terabytes"),
    ('h', "°C", 1., "c celsius centigrade"), ('h', "°F", 1., "f fahrenheit"), ('h', "K", 1., "k kelvin"),
];

fn measure(text: &str, here: &Here) -> Option<String> {
    let mut joined = format!(" {} ", words(text).join(" ").replace('°', " "));
    for (say, unit) in [("square feet", "sqft"), ("square foot", "sqft"), ("sq ft", "sqft"), ("square meters", "sqm"), ("square metres", "sqm"), ("square meter", "sqm"), ("sq m", "sqm"), ("square kilometers", "sqkm"), ("square kilometres", "sqkm"), ("sq km", "sqkm"), ("square miles", "sqmi"), ("square yards", "sqyd"), ("light years", "lightyears"),
        ("light year", "lightyear"), ("nautical miles", "nm"), ("fluid ounces", "floz"), ("fluid ounce", "floz"), ("km / h", "kmh"), ("m / s", "mps"), ("kilometers per hour", "kmh"), ("kilometres per hour", "kmh"), ("miles per hour", "mph"), ("degrees", ""), ("degree", "")] { joined = joined.replace(&format!(" {say} "), &format!(" {unit} ")); }
    let w: Vec<String> = joined.split_whitespace().map(str::to_string).collect();
    type Unit = (char, &'static str, f64, &'static str);
    let (mut units, mut amount): (Vec<(usize, &Unit)>, Option<(f64, usize)>) = (vec![], None);
    let (mut i, mut to, mut inches) = (0, None, None);
    while i < w.len() {
        let word = w[i].as_str();
        if let Some((n, took)) = number(&w[i..]) {
            // "100 k in c" is no hundred thousand.
            let took = if took == 2 && w[i + 1] == "k" && w.get(i + 2).is_some_and(|w| small(w, "in to")) { 1 } else { took };
            // "5 feet 11 inches" is one length.
            if let Some((a, _)) = amount { if units.len() == 1 && units[0].1.1 == "feet" && w.get(i + took).is_some_and(|u| small(u, "inch inches in")) && a.fract() == 0. && n < 12. { inches = Some((a, n)); amount = Some((a + n / 12., i)); i += took + 1; continue; } return None; }
            amount = Some((if took == 1 { w[i].parse().ok()? } else { n }, i + took));
            i += took;
            continue;
        }
        // "In" is a length only behind a number.
        let after = amount.is_some_and(|(_, e)| e == i);
        if let Some(u) = UNITS.iter().find(|u| small(word, u.3)).or_else(|| (word == "in" && after).then(|| UNITS.iter().find(|u| u.1 == "inches")).flatten()) {
            if word == "a" || units.len() > 1 { return None; }
            units.push((i, u));
        } else if small(word, "in to into") { to = Some(i); }
        else if !small(word, ASKING) && !small(word, "convert many there if = make") { return None; }
        i += 1;
    }
    let [(ia, a), (ib, b)] = units[..] else { return None };
    if a.0 != b.0 || a.1 == b.1 { return None; }
    // "How many feet in a mile", "feet in 2 miles" and "5 km in miles".
    let turned = match amount { Some((_, e)) => e == ib, None => w.iter().any(|w| w == "many") && to.is_some_and(|t| t > ia) };
    if amount.is_none() && !w.iter().any(|w| w == "many" || w == "a" || w == "an" || w == "one") { return None; }
    let (n, from, into) = (amount.map_or(1., |a| a.0), if turned { b } else { a }, if turned { a } else { b });
    let r = match (from.1, into.1) {
        ("°C", "°F") => n * 1.8 + 32., ("°F", "°C") => (n - 32.) / 1.8, ("°C", "K") => n + 273.15, ("K", "°C") => n - 273.15, ("°F", "K") => (n - 32.) / 1.8 + 273.15, ("K", "°F") => (n - 273.15) * 1.8 + 32.,
        _ => n * from.2 / into.2,
    };
    let one = |n: f64, u: &str| if n == 1. { match u { "feet" => "foot".into(), "inches" => "inch".into(), "stone" => "stone".into(), u if u.len() > 3 => u.trim_end_matches('s').to_string(), u => u.to_string() } } else { u.to_string() };
    let show = |n: f64, u: &Unit| format!("{}{}{}", if u.0 == 'h' { neat((n * 10.).round() / 10., here) } else if (n - n.round()).abs() < 1e-9 { neat(n, here) } else { about(n, here) }, if u.0 == 'h' && u.1 != "K" { "" } else { " " }, one(n, u.1));
    let emoji = match from.0 { 'l' => "📏", 'w' => "⚖️", 'h' => "🌡️", 't' => "⏱️", 'v' => "🥛", _ => "👌" };
    // The way people say how tall somebody is.
    let tall = |feet: f64, rest: f64| [(feet, "feet"), (rest, "inches")].iter().filter(|(n, _)| *n > 0.).map(|&(n, u)| format!("{} {}", neat(n, here), one(n, u))).collect::<Vec<_>>().join(" ");
    let from_said = match inches { Some((feet, rest)) if from.1 == "feet" => tall(feet, rest), _ => show(n, from) };
    let also = if into.1 == "feet" && small(from.1, "cm m") && (1. ..10.).contains(&r) && r.fract() > 0.01 {
        let whole = (r * 12.).round();
        format!(", about {}", tall((whole / 12.).floor(), whole % 12.))
    } else { String::new() };
    Some(format!("{from_said} = {}{also} {emoji}", show(r, into)))
}

fn clock(text: &str, here: &Here) -> Option<String> {
    let w: Vec<String> = words(text).into_iter().filter(|w| !small(w, "please hey the of tell me can you is right now exactly current it so ok do know s our a")).collect();
    let said = w.join(" ");
    let today = here.now.date_naive();
    let long = |d: NaiveDate| d.format("%A, %-d %B %Y").to_string();
    match said.as_str() {
        "what time" | "whats time" | "time" | "what time today" => return Some(format!("It's {} 🕐", here.clock(here.now.time()))),
        "what date" | "whats date" | "whats date today" | "what date today" | "what todays date" | "whats todays date" | "todays date" | "date today" | "what day today" | "whats day today" | "what day" | "which day today" | "what todays day" | "whats today" | "what today" => return Some(format!("It's {} 📅", long(today))),
        "what date tomorrow" | "whats date tomorrow" | "what day tomorrow" | "whats tomorrow" | "whats tomorrow date" | "whats tomorrows date" => return Some(format!("Tomorrow is {} 📅", long(today.succ_opt()?))),
        "what date yesterday" | "what day yesterday" | "what date was yesterday" | "what day was yesterday" | "whats yesterdays date" => return Some(format!("Yesterday was {} 📅", long(today.pred_opt()?))),
        "what year" | "which year" | "what year this" => return Some(format!("It's {} 📅", today.year())),
        _ => (),
    }
    // "How many days until christmas", "days till 1 january", "what day is 25 december".
    let (rest, count) = match ["how many days until ", "how many days till ", "how many days to ", "how many days left until ", "how many days left till ", "how many days left for ", "how many days for ", "days until ", "days till ", "how long until ", "how long till ", "how many days are left until ", "how many days are left till ", "how many sleeps until "].iter().find_map(|k| said.strip_prefix(k)) {
        Some(rest) => (rest, true),
        None => (["what day ", "which day ", "whats day on ", "what weekday "].iter().find_map(|k| said.strip_prefix(k))?.trim_start_matches("will be ").trim_start_matches("on "), false),
    };
    let next = |m: u32, d: u32| (today.year()..today.year() + 2).filter_map(|y| NaiveDate::from_ymd_opt(y, m, d)).find(|x| *x >= today);
    let (day, name) = match rest {
        "christmas" | "xmas" => (next(12, 25)?, Some("Christmas")), "christmas eve" => (next(12, 24)?, Some("Christmas Eve")), "new year" | "new years" | "new years day" => (next(1, 1)?, Some("New Year")), "new years eve" => (next(12, 31)?, Some("New Year's Eve")),
        "halloween" => (next(10, 31)?, Some("Halloween")), "valentines" | "valentines day" => (next(2, 14)?, Some("Valentine's Day")), "independence day" if here.country == "in" => (next(8, 15)?, Some("Independence Day")), "independence day" if here.country == "us" => (next(7, 4)?, Some("Independence Day")), "republic day" if here.country == "in" => (next(1, 26)?, Some("Republic Day")),
        rest => {
            let mut w = rest.split(' ');
            let one = (w.next()?, w.next());
            if let ((d, None), true) = (one, count) { if let Ok(wd) = d.parse::<Weekday>().map_err(|_| ()).and_then(|wd| if d.len() > 5 { Ok(wd) } else { Err(()) }) { (((1..8).filter_map(|n| today.checked_add_days(chrono::Days::new(n)))).find(|x| x.weekday() == wd)?, None) } else { return None } }
            else {
                let known = |w: &str| w.parse::<u32>().is_ok() || w.len() > 2 && w.chars().all(char::is_alphabetic);
                if rest.split(' ').count() > 3 || !rest.split(' ').all(known) || !rest.contains(|c: char| c.is_ascii_digit()) { return None; }
                match crate::engine::dates::read(rest, today)[..] { [d] if rest.split(' ').filter(|w| w.parse::<u32>().is_err()).count() == 1 => (d, None), _ => return None }
            }
        }
    };
    let when = day.format(if day.year() == today.year() || name.is_some() { "%A, %-d %B" } else { "%A, %-d %B %Y" });
    if !count { return Some(match name { Some(n) => format!("{n} is on {when} 📅"), None => format!("{} is a {} 📅", day.format("%-d %B %Y"), day.format("%A")) }); }
    let what = name.map_or(when.to_string(), |n| format!("{n} ({when})"));
    Some(match (day - today).num_days() { 0 => format!("{} is today! 🎉", name.map_or(when.to_string(), str::to_string)), 1 => format!("Just 1 day until {what} 🎉"), n if n > 0 => format!("{} days until {what} ⏳", neat(n as f64, here)), n => format!("{what} was {} days ago", -n) })
}

/// A coin, a die, or a number that nobody could have known.
fn chance(text: &str) -> Option<String> {
    let w: Vec<String> = words(text).into_iter().filter(|w| !small(w, "please hey the a me can you for could now")).collect();
    let any = |n: u64| { let mut b = [0u8; 8]; getrandom::fill(&mut b).ok()?; Some(u64::from_le_bytes(b) % n) };
    match w.join(" ").as_str() {
        "flip coin" | "toss coin" | "flip coin heads or tails" | "heads or tails" => Some(format!("{} 🪙", if any(2)? == 0 { "Heads" } else { "Tails" })),
        "roll dice" | "roll die" | "throw dice" | "roll one dice" => Some(format!("You rolled a {} 🎲", any(6)? + 1)),
        "roll 2 dice" | "roll two dice" => { let (a, b) = (any(6)? + 1, any(6)? + 1); Some(format!("{a} and {b}, that makes {} 🎲", a + b)) }
        _ => match &w[..] {
            [pick, more @ .., between, a, to, b] if small(pick, "pick choose random generate give number") && more.iter().all(|w| small(w, "random number any one")) && w.iter().any(|w| w == "number") && small(between, "between from") && small(to, "and to -") => {
                let (a, b): (u64, u64) = (a.parse().ok()?, b.parse().ok()?);
                (a < b && b < 1 << 50).then(|| any(b - a + 1)).flatten().map(|n| format!("{} 🎯", a + n))
            }
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn say(text: &str) -> Option<String> { known(text, &Here { country: "in".into(), now: chrono::DateTime::parse_from_rfc3339("2026-12-24T14:05:00+05:30").unwrap() }) }
    fn all(cases: &[(&str, &str)]) { for (text, want) in cases { assert_eq!(say(text).as_deref(), Some(*want), "{text}"); } }

    #[test]
    fn sums_are_done_without_a_model() {
        all(&[("what's 15% of 2350?", "15% of 2,350 = 352.5 🧮"), ("15 percent of 80", "15% of 80 = 12 🧮"), ("256/8", "256 ÷ 8 = 32 🧮"), ("12 x 7", "12 × 7 = 84 🧮"), ("12x7", "12 × 7 = 84 🧮"), ("what is 5 plus 3 times 2", "5 + 3 × 2 = 11 🧮"), ("(5+3)*2", "(5 + 3) × 2 = 16 🧮"),
            ("square root of 144", "√144 = 12 🧮"), ("2 to the power of 10", "2^10 = 1,024 🧮"), ("9 squared", "9^2 = 81 🧮"), ("20% off 1,500", "20% off 1,500 = 1,200 🧮"), ("1500 + 18%", "1,500 + 18% = 1,770 🧮"), ("10 divided by 3", "10 ÷ 3 ≈ 3.333333 🧮"), ("0.1 + 0.2", "0.1 + 0.2 = 0.3 🧮"),
            ("how much is 2.5 lakh times 4", "2,50,000 × 4 = 10,00,000 🧮"), ("-5 + 3", "−5 + 3 = −2 🧮"), ("what's 1,234 × 5,678?", "1,234 × 5,678 = 70,06,652 🧮")]);
        for other in ["2026-12-24", "what is 5", "15% of my salary", "10 / 0", "what is love", "divide the bill by 3", "5 +", "half of the team", "is 7 prime", "24/7 support", "open 2 tabs", "(5+3", "1 + 1 is easy right", "times square"] { assert_eq!(say(other), None, "{other}"); }
    }
    #[test]
    fn spoken_sums_need_the_whole_question() {
        for (said, digits) in [("What is twelve times nine?", "12 times 9"), ("twenty five plus zero", "25+0"),
            ("one hundred and five minus twenty-five.", "105 - 25"), ("two point zero five times 4", "2.05 * 4"), ("two point five times four", "2.5 * 4"),
            ("a dozen divided by three", "12 / 3"), ("half of eighty", "half of 80"),
            ("two point five million plus one", "2500000+1"), ("nine million eight hundred thousand and six plus one", "9800006+1"),
            ("square root of one hundred and forty four", "sqrt 144")] {
            let want = say(digits).unwrap();
            assert_eq!(say(said), Some(want), "{said}");
        }
        for other in ["one more thing", "two times I asked", "open one of nine", "one plus two tabs", "one plus two is it", "one plus and two", "one million million plus two", "one point plus two", "one two plus three", "one hundred a million plus two"] {
            assert_eq!(say(other), None, "{other}");
        }
    }
    #[test]
    fn measures_are_changed_without_a_model() {
        all(&[("5 km in miles", "5 km = 3.107 miles 📏"), ("convert 10 kg to pounds", "10 kg = 22.05 pounds ⚖️"), ("how many feet are in a mile?", "1 mile = 5,280 feet 📏"), ("how many cm in 6 feet", "6 feet = 182.9 cm 📏"), ("72f in c", "72°F = 22.2°C 🌡️"), ("what is 100 degrees fahrenheit in celsius", "100°F = 37.8°C 🌡️"),
            ("5 feet 11 inches in cm", "5 feet 11 inches = 180.3 cm 📏"), ("what is 172 cm in feet", "172 cm = 5.643 feet, about 5 feet 8 inches 📏"), ("182.8 cm in feet", "182.8 cm = 5.997 feet, about 6 feet 📏"), ("2 cups in ml", "2 cups = 473.2 ml 🥛"), ("how many ounces in a pound", "1 pound = 16 ounces ⚖️"), ("1000 sq ft in sq m", "1,000 sq ft = 92.9 m² 👌"), ("60 mph to kmh", "60 mph = 96.56 km/h 👌"), ("12 in to cm", "12 inches = 30.48 cm 📏"), ("how many seconds in a day", "1 day = 86,400 seconds ⏱️")]);
        for other in ["5 km in kg", "how many miles to delhi", "a 5 km run", "10 pounds in rupees", "2 cups of rice", "how many days until christmas eve dinner", "5 km", "miles davis", "how long is a day on mars", "3 days in goa"] { assert_eq!(say(other), None, "{other}"); }
    }
    #[test]
    fn the_clock_and_the_calendar() {
        all(&[("what time is it?", "It's 2:05 PM 🕐"), ("What's the date today?", "It's Thursday, 24 December 2026 📅"), ("what day is it", "It's Thursday, 24 December 2026 📅"), ("what's tomorrow's date", "Tomorrow is Friday, 25 December 2026 📅"), ("how many days until christmas", "Just 1 day until Christmas (Friday, 25 December) 🎉"),
            ("how many days till new year", "8 days until New Year (Friday, 1 January) ⏳"), ("days until 10 march", "76 days until Wednesday, 10 March 2027 ⏳"), ("what day is 15 august 2027", "15 August 2027 is a Sunday 📅"), ("how many days until friday", "Just 1 day until Friday, 25 December 🎉"), ("what year is it", "It's 2026 📅")]);
        for other in ["what time is it in london", "what day is my meeting", "what day is diwali", "how many days until my birthday", "time to go", "what time is the match", "date with ana", "how long until the build is done"] { assert_eq!(say(other), None, "{other}"); }
    }
    #[test]
    fn a_coin_and_a_die() {
        for _ in 0..20 {
            assert!(["Heads 🪙", "Tails 🪙"].contains(&say("flip a coin").unwrap().as_str()));
            let n: u32 = say("pick a random number between 5 and 7").unwrap().split(' ').next().unwrap().parse().unwrap();
            assert!((5..=7).contains(&n) && say("roll a dice").unwrap().starts_with("You rolled a "));
        }
        for other in ["flip the image", "roll back the change", "pick a number", "coin", "number between the lines"] { assert_eq!(say(other), None, "{other}"); }
    }
}
