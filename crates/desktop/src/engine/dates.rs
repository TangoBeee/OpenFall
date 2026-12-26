//! Dates as people and pages write them.
use chrono::{Datelike, NaiveDate};

/// The names of the months, whole and short, in the languages that most pages are in.
const MONTHS: [&str; 12] = [
    "january jan januar jänner janvier janv enero ene gennaio gen janeiro januari ocak styczeń stycznia январь января янв जनवरी",
    "february feb februar février fevrier févr fév febrero febbraio fevereiro fev februari şubat luty lutego февраль февраля фев फ़रवरी फरवरी",
    "march mar märz mars marzo março marco maart mrt mart maret marzec marca март марта मार्च",
    "april apr avril avr abril abr aprile nisan kwiecień kwietnia апрель апреля апр अप्रैल",
    "may mai mayo maggio mag maio mei mayıs maj maja май мая मई",
    "june jun juni juin junio giugno giu junho haziran czerwiec czerwca июнь июня июн जून",
    "july jul juli juillet juil julio luglio lug julho temmuz lipiec lipca июль июля июл जुलाई",
    "august aug août aout agosto ago augustus ağustos agustus sierpień sierpnia август августа авг अगस्त",
    "september sept sep septembre septiembre setiembre sett settembre set setembro eylül wrzesień września сентябрь сентября сен सितंबर सितम्बर",
    "october oct oktober okt octobre octubre ottobre ott outubro out ekim październik października октябрь октября окт अक्टूबर अक्तूबर",
    "november nov novembre noviembre novembro kasım listopad listopada ноябрь ноября ноя नवंबर नवम्बर",
    "december dec dezember dez décembre decembre déc diciembre dic dicembre dezembro aralık desember grudzień grudnia декабрь декабря дек दिसंबर दिसम्बर",
];
fn month(word: &str) -> Option<u32> {
    MONTHS.iter().position(|m| m.split(' ').any(|m| m == word)).map(|i| i as u32 + 1)
}

#[derive(Debug, PartialEq)]
enum Tok { Num(u32, usize), Word(String) }
use Tok::*;
/// Numbers, with how many digits they have, and words. "1月12日" are four of them, as is "12th Jan 27".
fn toks(text: &str) -> Vec<Tok> {
    let (mut out, mut rest) = (vec![], text.trim());
    while let Some(c) = rest.chars().next() {
        let kind = |c: char| if c.is_ascii_digit() { 1 } else if c.is_alphabetic() || !c.is_ascii() && !c.is_whitespace() && c.is_alphanumeric() || ('\u{900}'..'\u{980}').contains(&c) { 2 } else { 0 };
        let end = rest.find(|d| kind(d) != kind(c)).unwrap_or(rest.len());
        match kind(c) {
            1 => out.push(Num(rest[..end].parse().unwrap_or(u32::MAX), end)),
            2 => out.push(Word(rest[..end].to_lowercase())),
            _ => {}
        }
        rest = &rest[end..];
    }
    out
}
fn is_year(t: &Tok) -> Option<i32> { match t { Num(n, 4) if (1900..2100).contains(n) => Some(*n as i32), _ => None } }
/// The next such day, for one that was given without its year.
fn coming(month: u32, day: u32, today: NaiveDate) -> Option<NaiveDate> {
    (today.year()..today.year() + 5).filter_map(|y| NaiveDate::from_ymd_opt(y, month, day)).find(|d| *d >= today)
}

/// The date a text names. Two when it can be read either way, as 03/04 can: day first, then month first.
pub fn read(text: &str, today: NaiveDate) -> Vec<NaiveDate> {
    let t = toks(text);
    let make = |y: Option<i32>, m: u32, d: u32| match y { Some(y) => NaiveDate::from_ymd_opt(y, m, d), None => coming(m, d, today) };
    let year = t.iter().find_map(is_year);
    let word = |i: usize, w: &[&str]| matches!(t.get(i), Some(Word(s)) if w.contains(&s.as_str()));
    // 2027年1月12日
    for i in 0..t.len() {
        if let (Num(m, _), true, Some(Num(d, _))) = (&t[i], word(i + 1, &["月", "월"]), t.get(i + 2)) {
            if word(i + 3, &["日", "일", "号"]) { return make(year, *m, *d).into_iter().collect(); }
        }
    }
    let small = |i: usize| match t[i] { Num(d, n) if n < 3 && (1..=31).contains(&d) => Some(d), _ => None };
    if let Some((k, m)) = t.iter().enumerate().find_map(|(i, w)| match w { Word(w) => month(w).map(|m| (i, m)), _ => None }) {
        // The number that is closest to the month is its day: "12, Tuesday, January 2027".
        let near = (0..t.len()).filter_map(|i| small(i).map(|d| (i.abs_diff(k), i > k, d))).min();
        return near.and_then(|(_, _, d)| make(year, m, d)).into_iter().collect();
    }
    let nums: Vec<(u32, usize)> = t.iter().filter_map(|t| match t { Num(n, l) => Some((*n, *l)), _ => None }).collect();
    if t.len() != nums.len() || !text.trim().contains(['/', '-', '.']) || text.contains(':') { return vec![]; }
    let either = |a: u32, b: u32, y: Option<i32>| { let mut v: Vec<_> = [make(y, b, a), make(y, a, b)].into_iter().flatten().collect(); v.dedup(); v };
    match nums[..] {
        [(y, 4), (m, _), (d, _)] => make(Some(y as i32), m, d).into_iter().collect(),
        [(a, 1..=2), (b, 1..=2), (y, 4)] => either(a, b, Some(y as i32)),
        [(a, 1..=2), (b, 1..=2), (y, 2)] => either(a, b, Some(2000 + y as i32)),
        [(a, 1..=2), (b, 1..=2)] if text.contains('/') => either(a, b, None),
        _ => vec![],
    }
}

/// Does this text name that day, alone or as an end of some days: "12 – 15 January"?
pub fn shows(text: &str, day: NaiveDate) -> bool {
    let t = toks(text);
    let (named, year) = (t.iter().any(|w| matches!(w, Word(w) if month(w) == Some(day.month()))), t.iter().filter_map(is_year).collect::<Vec<_>>());
    read(text, day).contains(&day)
        || named && t.iter().any(|n| matches!(n, Num(d, 1..=2) if *d == day.day())) && (year.is_empty() || year.contains(&day.year()))
}

/// The month that stands over a calendar, "January 2027", and the year if it says one.
pub fn month_of(text: &str) -> Option<(Option<i32>, u32)> {
    if text.len() > 60 { return None; }
    let t = toks(text);
    match &t[..] {
        [Num(y, 4), Word(a), Num(m, 1..=2), Word(b)] if matches!((a.as_str(), b.as_str()), ("年", "月") | ("년", "월")) && (1..=12).contains(m) => return Some((Some(*y as i32), *m)),
        [Num(a, _), Num(b, _)] if text.contains(['/', '-', '.']) => {
            let (y, m) = if is_year(&t[0]).is_some() { (*a, *b) } else { (*b, *a) };
            return ((1900..2100).contains(&y) && (1..=12).contains(&m)).then_some((Some(y as i32), m));
        }
        _ => {}
    }
    let mut months = t.iter().filter_map(|w| match w { Word(w) => month(w), _ => None });
    let (m, year) = (months.next()?, t.iter().find_map(is_year));
    let words = t.iter().filter(|t| matches!(t, Word(_))).count();
    let days = t.iter().any(|t| matches!(t, Num(_, n) if *n != 4));
    (months.next().is_none() && !days && if year.is_some() { words < 4 } else { words == 1 }).then_some((year, m))
}
/// "2027" and nothing else.
pub fn year_of(text: &str) -> Option<i32> { match &toks(text)[..] { [t] => is_year(t), _ => None } }

/// The day of the month a square of a calendar stands for: "12", or "12 ₹4,500" where it shows more.
pub fn day_of(text: &str) -> Option<u32> {
    match toks(text)[..] { [Num(d, 1..=2), ..] if (1..=31).contains(&d) && !text.contains([':', '/']) => Some(d), _ => None }
}

/// The date as a field asks for it: "dd/mm/yyyy" in what it says.
pub fn written(pattern: &str, day: NaiveDate) -> Option<String> {
    pattern.to_lowercase().split(|c: char| c.is_whitespace() || "()[],:".contains(c)).find_map(|p| {
        let sep = p.chars().find(|c| "/.-".contains(*c))?;
        let parts: Vec<&str> = p.trim_end_matches(['/', '.']).split(sep).collect();
        let whole = |s: &str| s.chars().next().filter(|c| s.chars().all(|d| d == *c));
        if parts.len() != 3 || parts.iter().any(|s| s.is_empty() || whole(s).is_none()) { return None; }
        let m = parts.iter().position(|s| matches!(whole(s), Some('m' | 'м')))?;
        let y = parts.iter().rposition(|s| s.chars().count() == 4)?;
        let d = (0..3).find(|i| *i != m && *i != y).filter(|i| matches!(whole(parts[*i]), Some('d' | 't' | 'j' | 'g' | 'д')))?;
        let two = |s: &str, n: u32| if s.chars().count() > 1 { format!("{n:02}") } else { n.to_string() };
        let mut out = [String::new(), String::new(), String::new()];
        (out[m], out[y], out[d]) = (two(parts[m], day.month()), day.year().to_string(), two(parts[d], day.day()));
        Some(out.join(&sep.to_string()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn on(y: i32, m: u32, d: u32) -> NaiveDate { NaiveDate::from_ymd_opt(y, m, d).unwrap() }

    #[test]
    fn dates_are_read_in_any_writing() {
        let today = on(2026, 12, 24);
        for s in ["2027-01-12", "12 January 2027", "January 12, 2027", "Jan 12", "12th of Jan", "Tue, 12 Jan 2027", "Choose Tuesday, January 12th, 2027", "12, Tuesday, January 2027. Available. Select as check-in date.",
            "12 janvier 2027", "12. Januar 2027", "12 जनवरी 2027", "2027年1月12日", "1月12日", "2027년 1월 12일", "12 января 2027 г."] {
            assert_eq!(read(s, today), [on(2027, 1, 12)], "{s}");
        }
        assert_eq!(read("12/01/2027", today), [on(2027, 1, 12), on(2027, 12, 1)]);
        assert_eq!(read("01/12/2027", today), [on(2027, 12, 1), on(2027, 1, 12)]);
        assert_eq!(read("25.12.2026", today), [on(2026, 12, 25)]);
        assert_eq!(read("12/25/26", today), [on(2026, 12, 25)]);
        assert_eq!(read("24 December", today), [today]);
        for s in ["January 2027", "2027", "12", "Goa", "5 nights", "10:30", "1.5", "98765 43210", "31 February 2027", "-81", "March of the penguins", "3.5.1"] { assert_eq!(read(s, today), [], "{s}"); }
    }
    #[test]
    fn a_field_shows_a_day() {
        let day = on(2027, 1, 12);
        for s in ["2027-01-12", "12/01/2027", "01/12/2027", "12 Jan", "12 – 15 January 2027", "Jan 12 – 15", "Tue, Jan 12", "12 Jan – 3 Feb"] { assert!(shows(s, day), "{s}"); }
        for s in ["2027-01-13", "12 Feb 2027", "12 January 2028", "Select date", "January 2027", "12"] { assert!(!shows(s, day), "{s}"); }
    }
    #[test]
    fn a_month_stands_over_its_days() {
        for (s, m) in [("January 2027", (Some(2027), 1)), ("Jan 2027", (Some(2027), 1)), ("December", (None, 12)), ("2027年1月", (Some(2027), 1)), ("janvier 2027", (Some(2027), 1)), ("01/2027", (Some(2027), 1)), ("2027-01", (Some(2027), 1)), ("enero de 2027", (Some(2027), 1))] {
            assert_eq!(month_of(s), Some(m), "{s}");
        }
        for s in ["12 January 2027", "2027", "The best films of January", "Jan 5 to Feb 3", "Sales", "May I help you?", "13/2027", "1/2"] { assert_eq!(month_of(s), None, "{s}"); }
        assert_eq!((day_of("12"), day_of("12 ₹4,500"), day_of("32"), day_of("12:30"), day_of("Goa"), day_of("2027")), (Some(12), Some(12), None, None, None, None));
    }
    #[test]
    fn a_date_is_written_as_the_field_asks() {
        let day = on(2027, 1, 2);
        for (p, s) in [("dd/mm/yyyy", "02/01/2027"), ("Date (MM/DD/YYYY)", "01/02/2027"), ("yyyy-mm-dd", "2027-01-02"), ("d/m/yyyy", "2/1/2027"), ("TT.MM.JJJJ", "02.01.2027"), ("jj/mm/aaaa", "02/01/2027"), ("e.g. dd-mm-yyyy", "02-01-2027"), ("дд.мм.гггг", "02.01.2027")] {
            assert_eq!(written(p, day).as_deref(), Some(s), "{p}");
        }
        for p in ["Check-in date", "and/or", "a/b/c", "Select date", "www.mm.dddd", ""] { assert_eq!(written(p, day), None, "{p}"); }
    }
}
