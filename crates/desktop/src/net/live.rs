//! What is different every hour and has a free public service that tells it exactly: the weather, the
//! time somewhere, what money and coins are worth. No key and no account. What goes out is a place or
//! two currencies, never the question itself.
use super::fetch::Got;
use chrono::{DateTime, Datelike, Days, FixedOffset, NaiveDate, NaiveDateTime, Timelike, Weekday};
use serde_json::Value;

/// Reads some addresses at the same time.
pub type Read<'a> = &'a dyn Fn(&[String]) -> Vec<Result<Got, String>>;

/// Where and when the person is.
#[derive(Clone, Debug)]
pub struct Here { pub country: String, pub now: DateTime<FixedOffset> }
impl Here {
    pub fn new() -> Self { Self { country: super::navigation::country().unwrap_or_default().into(), now: chrono::Local::now().fixed_offset() } }
    /// "3:05 PM" where people say it so, else "15:05".
    pub fn clock(&self, t: impl Timelike) -> String {
        let halves = ["us", "in", "au", "ca", "nz", "ph", "pk", "bd", "eg", "sa", "ae", "my", "sg", "co", "lk", "np", "mx", "kr"].contains(&self.country.as_str());
        if !halves { return format!("{:02}:{:02}", t.hour(), t.minute()); }
        let (pm, h) = t.hour12();
        format!("{h}:{:02} {}", t.minute(), if pm { "PM" } else { "AM" })
    }
    fn hotter(&self) -> bool { ["us", "bs", "bz", "ky", "lr", "pw", "fm", "mh"].contains(&self.country.as_str()) }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Weather { place: String, day: Day, about: About },
    Time { place: String },
    /// So much of the first in the second.
    Money { amount: f64, from: &'static str, to: &'static str },
    Coin { amount: f64, coin: &'static str, to: &'static str },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Day { Now, Today, Ahead(u64), On(Weekday), Date(u32, u32), Weekend, Week }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum About { All, Rain, Snow, Damp, Wind, Sunrise, Sunset }

/// What is known now: said as people say it, and more of it for a model that has to work with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known { pub say: String, pub more: String, pub from: &'static str }

/// The words of a question, small, with numbers and signs on their own: "What's 5,000₹ in US$?" is
/// "whats 5000 ₹ in us $".
pub fn words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for w in text.to_lowercase().replace(['’', '\''], "'").split_whitespace() {
        let comma = w.ends_with(',');
        let w = w.trim_matches(|c: char| ",.?!:;\"“”()".contains(c) && !(c == '.' && w.len() > 1 && w[1..].starts_with(|d: char| d.is_ascii_digit())));
        let w = match w.strip_suffix("'s") { Some(own) if !["what", "how", "where", "when", "who", "it", "that", "there"].contains(&own) => own.to_string(), _ => w.replace('\'', "") };
        let w = if w.contains(|c: char| c.is_ascii_digit()) { w } else { w.replace('.', "") };
        // A new word where a number, a sign or letters begin.
        let kind = |c: char| if c.is_ascii_digit() || matches!(c, '.' | ',') { 0 } else if c.is_alphabetic() || c == '-' { 1 } else { 2 };
        let mut part = String::new();
        for c in w.chars() {
            if part.chars().last().is_some_and(|l| kind(l) != kind(c) && !(kind(l) == 1 && c.is_ascii_digit())) { out.push(std::mem::take(&mut part)); }
            part.push(c);
        }
        out.push(part);
        if comma { out.push(",".into()); }
    }
    let digit = |w: &str| w.starts_with(|c: char| c.is_ascii_digit());
    // "27th" is 27, and 5,000 is 5000.
    let th = |i: usize| i > 0 && matches!(out[i].as_str(), "st" | "nd" | "rd" | "th") && digit(&out[i - 1]);
    (0..out.len()).filter(|i| !out[*i].is_empty() && !th(*i)).map(|i| if digit(&out[i]) { out[i].replace(',', "") } else { out[i].clone() }).collect()
}

/// A number at the start of these words and how many of them it takes: "2.5 lakh" is 250000 and two.
pub fn number(w: &[String]) -> Option<(f64, usize)> {
    let n: f64 = w.first().filter(|w| w.starts_with(|c: char| c.is_ascii_digit() || c == '.'))?.parse().ok()?;
    let by = w.get(1).and_then(|s| Some(match s.as_str() { "hundred" => 1e2, "k" | "thousand" => 1e3, "lakh" | "lakhs" | "lac" | "lacs" => 1e5, "million" | "mn" => 1e6, "crore" | "crores" | "cr" => 1e7, "billion" | "bn" => 1e9, _ => return None }));
    Some((n * by.unwrap_or(1.), 1 + usize::from(by.is_some())))
}

const MONEY: &[(&str, &str, &str)] = &[
    ("USD", "$", "usd dollar dollars buck bucks $"), ("EUR", "€", "eur euro euros €"), ("INR", "₹", "inr rupee rupees rs ₹"), ("GBP", "£", "gbp pound pounds quid sterling £"), ("JPY", "¥", "jpy yen ¥"), ("CNY", "CN¥", "cny yuan renminbi rmb"),
    ("AED", "", "aed dirham dirhams"), ("SAR", "", "sar riyal riyals"), ("AUD", "A$", "aud"), ("CAD", "C$", "cad"), ("SGD", "S$", "sgd"), ("NZD", "NZ$", "nzd"), ("HKD", "HK$", "hkd"), ("CHF", "", "chf franc francs"), ("KRW", "₩", "krw won ₩"),
    ("THB", "฿", "thb baht ฿"), ("MYR", "", "myr ringgit"), ("IDR", "", "idr rupiah"), ("PHP", "₱", "php ₱"), ("VND", "₫", "vnd dong ₫"), ("TRY", "₺", "try lira ₺"), ("BRL", "R$", "brl"), ("MXN", "MX$", "mxn peso pesos"), ("ZAR", "", "zar rand"),
    ("SEK", "", "sek"), ("NOK", "", "nok"), ("DKK", "", "dkk"), ("PLN", "zł", "pln zloty"), ("CZK", "", "czk koruna"), ("HUF", "", "huf forint"), ("ILS", "₪", "ils shekel shekels ₪"), ("RUB", "₽", "rub ruble rubles ₽"), ("UAH", "₴", "uah hryvnia ₴"),
    ("PKR", "", "pkr"), ("LKR", "", "lkr"), ("NPR", "", "npr"), ("BDT", "৳", "bdt taka ৳"), ("KWD", "", "kwd dinar dinars"), ("QAR", "", "qar"), ("OMR", "", "omr"), ("BHD", "", "bhd"), ("EGP", "", "egp"), ("NGN", "₦", "ngn naira ₦"), ("KES", "", "kes"),
];
/// Money that shares its name with another, by whose it is.
const WHOSE: &[(&str, &str)] = &[("us dollar", "usd"), ("american dollar", "usd"), ("canadian dollar", "cad"), ("australian dollar", "aud"), ("singapore dollar", "sgd"), ("hong kong dollar", "hkd"), ("new zealand dollar", "nzd"), ("british pound", "gbp"),
    ("egyptian pound", "egp"), ("indian rupee", "inr"), ("pakistani rupee", "pkr"), ("sri lankan rupee", "lkr"), ("nepali rupee", "npr"), ("nepalese rupee", "npr"), ("indonesian rupiah", "idr"), ("japanese yen", "jpy"), ("chinese yuan", "cny"), ("korean won", "krw"),
    ("saudi riyal", "sar"), ("qatari riyal", "qar"), ("omani rial", "omr"), ("uae dirham", "aed"), ("swiss franc", "chf"), ("swedish krona", "sek"), ("norwegian krone", "nok"), ("danish krone", "dkk"), ("philippine peso", "php"), ("mexican peso", "mxn"),
    ("brazilian real", "brl"), ("turkish lira", "try"), ("thai baht", "thb"), ("russian ruble", "rub"), ("south african rand", "zar"), ("kuwaiti dinar", "kwd"), ("us $", "usd")];
const COINS: &[(&str, &str, &str)] = &[("BTC", "Bitcoin", "btc bitcoin bitcoins"), ("ETH", "Ethereum", "eth ethereum ether"), ("SOL", "Solana", "sol solana"), ("XRP", "XRP", "xrp ripple"), ("DOGE", "Dogecoin", "doge dogecoin"), ("ADA", "Cardano", "ada cardano"),
    ("LTC", "Litecoin", "ltc litecoin"), ("DOT", "Polkadot", "polkadot"), ("AVAX", "Avalanche", "avax"), ("SHIB", "Shiba Inu", "shib")];

/// The money that is paid with in a country.
pub fn own_money(country: &str) -> &'static str {
    match country {
        "in" => "INR", "gb" => "GBP", "jp" => "JPY", "cn" => "CNY", "ae" => "AED", "sa" => "SAR", "au" => "AUD", "ca" => "CAD", "sg" => "SGD", "nz" => "NZD", "hk" => "HKD", "ch" => "CHF", "kr" => "KRW", "th" => "THB", "my" => "MYR", "id" => "IDR",
        "ph" => "PHP", "vn" => "VND", "tr" => "TRY", "br" => "BRL", "mx" => "MXN", "za" => "ZAR", "se" => "SEK", "no" => "NOK", "dk" => "DKK", "pl" => "PLN", "cz" => "CZK", "hu" => "HUF", "il" => "ILS", "ru" => "RUB", "ua" => "UAH", "pk" => "PKR",
        "lk" => "LKR", "np" => "NPR", "bd" => "BDT", "kw" => "KWD", "qa" => "QAR", "om" => "OMR", "bh" => "BHD", "eg" => "EGP", "ng" => "NGN", "ke" => "KES",
        "de" | "fr" | "es" | "it" | "nl" | "be" | "at" | "ie" | "pt" | "gr" | "fi" | "sk" | "si" | "ee" | "lv" | "lt" | "lu" | "mt" | "cy" | "hr" => "EUR",
        _ => "USD",
    }
}

/// "₹7,81,234", "$1,299.50" or "AED 367.25".
pub fn sum(amount: f64, money: &str) -> String {
    let places = match amount.abs() { a if a >= 1000. || a == a.trunc() => 0, a if a >= 1. => 2, a if a >= 0.01 => 4, _ => 8 };
    let n = grouped(amount, places, ["INR", "PKR", "NPR", "BDT", "LKR"].contains(&money));
    match MONEY.iter().find(|m| m.0 == money).map_or("", |m| m.1) { "" => format!("{money} {n}"), sign => format!("{sign}{n}") }
}
/// A number with its thousands apart, or as they are in India: 12,34,567.
pub fn grouped(n: f64, places: usize, lakhs: bool) -> String {
    let text = format!("{:.places$}", n.abs());
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        let left = whole.len() - i;
        if i > 0 && (left == 3 || left > 3 && if lakhs { (left - 3) % 2 == 0 } else { left % 3 == 0 }) { out.push(','); }
        out.push(c);
    }
    format!("{}{out}{}{part}", if n < 0. && text.contains(|c: char| ('1'..='9').contains(&c)) { "−" } else { "" }, if part.is_empty() { "" } else { "." })
}

fn small(w: &str, of: &str) -> bool { of.split(' ').any(|o| o == w) }
const ASKING: &str = "what whats is are the a an tell me please can could you do does i will would it be to there hey so and now right current currently today todays at moment much how hows know give say check show exactly";

fn money(text: &str, own: &'static str) -> Option<Ask> {
    let mut joined = format!(" {} ", words(text).join(" "));
    for (name, code) in WHOSE { for name in [format!(" {name}s "), format!(" {name} ")] { joined = joined.replace(&name, &format!(" {code} ")); } }
    let w: Vec<String> = joined.split_whitespace().map(str::to_string).collect();
    let (mut units, mut amount, mut sure): (Vec<(usize, &'static str, bool)>, _, _) = (vec![], None, false);
    let mut i = 0;
    while i < w.len() {
        if let Some((n, took)) = number(&w[i..]) {
            if amount.replace((n, i, i + took)).is_some() { return None; }
            i += took;
            continue;
        }
        let word = w[i].as_str();
        if let Some(m) = MONEY.iter().find(|m| small(word, m.2)) { units.push((i, m.0, false)); }
        else if let Some(c) = COINS.iter().find(|c| small(word, c.2)) { units.push((i, c.0, true)); }
        else if small(word, "rate rates price prices value worth convert conversion exchange cost costs much equal equals trading") { sure = true; }
        else if !small(word, ASKING) && !small(word, "in into of vs versus against = - for live latest coin my many make") { return None; }
        i += 1;
    }
    let (n, from, to) = match (&units[..], amount) {
        // "How many rupees are 100 dollars": the number says which one there is.
        ([a, b], Some((n, s, e))) => if b.0 == e || b.0 + 1 == s && a.0 != e { (n, b, Some(a)) } else { (n, a, Some(b)) },
        ([a, b], None) => (1., a, Some(b)),
        ([a], n) if sure => (n.map_or(1., |n| n.0), a, None),
        _ => return None,
    };
    match (from, to) {
        ((_, coin, true), to) => Some(Ask::Coin { amount: n, coin, to: to.map_or(Some(own), |t| (!t.2).then_some(t.1))? }),
        ((_, from, false), Some((_, coin, true))) if amount.is_none() => Some(Ask::Coin { amount: 1., coin, to: from }),
        ((_, from, false), to) => { let to = to.map_or(Some(own), |t| (!t.2).then_some(t.1))?; (*from != to).then_some(Ask::Money { amount: n, from, to }) }
    }
}

/// The name of a place among other words that are all known: "delhi" in "whats the weather in delhi
/// tomorrow" and in "delhi weather". None where something else is asked as well.
fn place(w: &[String], known: &dyn Fn(&str) -> bool, about: &str) -> Option<String> {
    let far = |w: &String| !known(w) && w != ",";
    let (first, last) = (w.iter().position(far)?, w.iter().rposition(far)?);
    let span = &w[first..=last];
    if span.len() > 6 || span.iter().any(|s| small(s, "my here our home this that your me best good") || s.starts_with(|c: char| c.is_ascii_digit())) { return None; }
    // What stands between the parts of a name: "isle of man", "paris in france".
    if span.iter().any(|s| s != "," && known(s) && !small(s, "of the and in")) { return None; }
    let before: Vec<&str> = w[..first].iter().rev().map(String::as_str).filter(|s| *s != "the").take(1).collect();
    let led = before.iter().any(|s| *s == "|" || small(s, "in at for of near around") || small(s, about));
    if !led && !w.get(last + 1).is_some_and(|s| small(s, about)) { return None; }
    Some(span.iter().map(|s| if s == "in" { "," } else { s }).collect::<Vec<_>>().join(" ").replace(" ,", ","))
}

fn weekday(w: &str) -> Option<Weekday> { if w.len() < 6 { None } else { w.parse().ok() } }

fn weather(text: &str, today: NaiveDate) -> Option<Ask> {
    let mut w = words(text);
    let has = |w: &[String], of: &str| w.iter().any(|w| small(w, of));
    if !has(&w, "weather temperature temp forecast rain raining rains rainy umbrella snow snowing sunny hot cold warm chilly humid humidity windy wind sunrise sunset") { return None; }
    let mut day = Day::Now;
    let joined = w.join(" ");
    for (say, d) in [("day after tomorrow", Day::Ahead(2)), ("this weekend", Day::Weekend), ("the weekend", Day::Weekend), ("weekend", Day::Weekend), ("this week", Day::Week), ("next week", Day::Week), ("the week", Day::Week), ("next few days", Day::Week), ("coming days", Day::Week), ("tomorrow", Day::Ahead(1)), ("tonight", Day::Today), ("today", Day::Today), ("todays", Day::Today)] {
        if format!(" {joined} ").contains(&format!(" {say} ")) { day = d; w = format!(" {joined} ").replacen(&format!(" {say} "), " | ", 1).split_whitespace().map(str::to_string).collect(); break; }
    }
    for i in 0..w.len() {
        if i < w.len() && w[i] == "next" && number(&w[i + 1..]).is_some() && w.get(i + 2).is_some_and(|w| w == "days") { day = Day::Week; w.splice(i..i + 3, ["|".to_string()]); break; }
        if let Some(d) = weekday(&w[i]) { day = Day::On(d); w[i] = "|".into(); }
        // "27 december", "dec 27th".
        else if let Some([a, b]) = w.get(i..i + 2) {
            let two = format!("{a} {b}");
            let digit = |s: &str| s.starts_with(|c: char| c.is_ascii_digit());
            if digit(a) != digit(b) {
                if let [d] = crate::engine::dates::read(&two, today)[..] { day = Day::Date(d.month(), d.day()); w.splice(i..i + 2, ["|".to_string()]); break; }
            }
        }
    }
    let about = if has(&w, "sunrise") { About::Sunrise } else if has(&w, "sunset") { About::Sunset } else if has(&w, "rain raining rains rainy umbrella") { About::Rain } else if has(&w, "snow snowing") { About::Snow }
        else if has(&w, "humid humidity") { About::Damp } else if has(&w, "wind windy") { About::Wind } else { About::All };
    let known = |s: &str| s == "|" || small(s, ASKING) || small(s, "weather temperature temp forecast rain raining rains rainy umbrella snow snowing sunny hot cold warm chilly humid humidity windy wind sunrise sunset \
        in at for of on near around like outside going gonna need take carry any chance chances expected degrees celsius fahrenheit report update looking look get got when time this next coming by speed level over conditions");
    Some(Ask::Weather { place: place(&w, &known, "weather temperature temp forecast humidity sunrise sunset")?, day, about })
}

fn time(text: &str) -> Option<Ask> {
    let w = words(text);
    let known = |s: &str| small(s, ASKING) || small(s, "time in at for of local clock");
    let at = w.iter().position(|w| w == "time")?;
    // "Time in goa" and "goa time", and not "screen time in goa".
    if w.iter().any(|w| w == "in") { if w[..at].iter().any(|w| !known(w)) { return None; } }
    else if w.iter().rposition(|w| !small(w, "now right today please currently")) != Some(at) { return None; }
    Some(Ask::Time { place: place(&w, &known, "time")? })
}

/// What is asked, when it is one of these things and nothing else.
pub fn ask(text: &str, here: &Here) -> Option<Ask> {
    if text.len() > 120 { return None; }
    weather(text, here.now.date_naive()).or_else(|| time(text)).or_else(|| money(text, own_money(&here.country)))
}

/// A place on earth. Its zone is the name that computers know its time by.
#[derive(Clone, Debug, Default, PartialEq)]
struct Spot { name: String, at: Option<(f64, f64)>, zone: Option<String> }

fn titled(s: &str) -> String {
    s.split(' ').map(|w| if small(w, "of the and") { w.to_string() } else { let mut c = w.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()) }).collect::<Vec<_>>().join(" ")
}

/// The places that this computer keeps the time of: some hundred big cities, and every country.
fn zones(place: &str) -> Vec<Spot> {
    let read = |file: &str| std::fs::read_to_string(format!("/usr/share/zoneinfo/{file}")).unwrap_or_default();
    zones_in(place, &read("zone.tab"), &read("iso3166.tab"))
}
fn zones_in(place: &str, table: &str, countries: &str) -> Vec<Spot> {
    let name = match place { "uk" | "england" | "britain" | "great britain" | "united kingdom" | "scotland" | "wales" => "britain (uk)", "usa" | "us" | "america" | "states" => "united states", "uae" | "emirates" => "united arab emirates", "south korea" | "korea" => "korea (south)", "holland" => "netherlands", "nyc" => "new york", p => p };
    let code = countries.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')).find(|(_, n)| n.to_lowercase() == name).map(|(c, _)| c);
    // "+513030-0000731": degrees, minutes and seconds.
    let part = |s: &str| -> Option<f64> {
        let (n, wide) = (s.get(1..)?, if matches!(s.len(), 5 | 7) { 2 } else { 3 });
        let of = |r: std::ops::Range<usize>| n.get(r).and_then(|p| p.parse::<f64>().ok());
        Some((of(0..wide)? + of(wide..wide + 2)? / 60. + of(wide + 2..wide + 4).unwrap_or(0.) / 3600.) * if s.starts_with('-') { -1. } else { 1. })
    };
    table.lines().filter(|l| !l.starts_with('#')).filter_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        let [c, at, zone, ..] = f[..] else { return None };
        let city = zone.rsplit('/').next()?.replace('_', " ");
        if code.map_or(city.to_lowercase() != name, |code| c != code) { return None; }
        let cut = at[1..].find(['+', '-'])? + 1;
        Some(Spot { name: city, at: part(&at[..cut]).zip(part(&at[cut..])), zone: Some(zone.to_string()) })
    }).collect()
}

/// How far the clocks of a zone are from the common time, in seconds.
fn offset(zone: &str) -> Option<i32> {
    if cfg!(windows) || !zone.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_-+".contains(&b)) || !std::path::Path::new("/usr/share/zoneinfo").join(zone).is_file() { return None; }
    let out = std::process::Command::new("date").arg("+%z").env("TZ", zone).stderr(std::process::Stdio::null()).output().ok()?;
    let said = String::from_utf8(out.stdout).ok()?;
    let n: i32 = said.trim().get(1..)?.parse().ok()?;
    Some((n / 100 * 3600 + n % 100 * 60) * if said.starts_with('-') { -1 } else { 1 })
}

fn json(got: Option<&Result<Got, String>>) -> Result<Value, String> {
    let got = got.ok_or("nobody answered")?.as_ref().map_err(String::clone)?;
    serde_json::from_str(&got.body).map_err(|_| "it gave no answer".into())
}

/// Finds a place by its name. The finder of names takes "goa" for a city in Italy, so a place that is
/// not big and called exactly so has to be in the encyclopedia.
fn spot(place: &str, here: &Here, read: Read) -> Result<Spot, String> {
    let own = zones(place);
    if let [one] = &own[..] { return Ok(one.clone()); }
    let name = place.split(',').next().unwrap_or(place).trim();
    let whole = titled(&place.replace(", ", " "));
    let pages = match place.split_once(", ") { Some((a, b)) => format!("{}, {}|{whole}", titled(a), titled(b)), None => match whole.rsplit_once(' ') { Some((a, b)) => format!("{whole}|{a}, {b}"), None => whole.clone() } };
    let ask = |pattern: &str, text: &str| super::results::address(pattern, text);
    let got = read(&[ask("https://geocoding-api.open-meteo.com/v1/search?count=10&language=en&format=json&name={}", name), ask("https://en.wikipedia.org/w/api.php?action=query&format=json&redirects=1&prop=coordinates%7Cdescription&titles={}", &pages)]);
    let (found, told) = (json(got.first()), json(got.get(1)));
    let all: Vec<&Value> = found.as_ref().ok().and_then(|v| v["results"].as_array()).map(|a| a.iter().filter(|r| r["name"].as_str().is_some_and(|n| n.to_lowercase() == name)).collect()).unwrap_or_default();
    let made = |r: &Value| {
        let (n, c) = (r["name"].as_str().unwrap_or_default(), r["country"].as_str().unwrap_or_default());
        let abroad = r["country_code"].as_str().is_none_or(|c| !c.eq_ignore_ascii_case(&here.country));
        Spot { name: if abroad && !c.is_empty() && c != n { format!("{n}, {c}") } else { n.into() }, at: r["latitude"].as_f64().zip(r["longitude"].as_f64()), zone: r["timezone"].as_str().map(Into::into) }
    };
    let people = |r: &&&Value| r["population"].as_u64().unwrap_or(0);
    let near = |r: &&&Value| r["country_code"].as_str().is_some_and(|c| c.eq_ignore_ascii_case(&here.country));
    let simple = !place.contains(',');
    let big: Vec<&&Value> = all.iter().filter(|r| simple && people(r) >= 100_000).collect();
    if let Some(r) = big.iter().copied().filter(near).max_by_key(people).or_else(|| big.iter().copied().max_by_key(people)) { return Ok(made(r)); }
    if let Some(page) = told.as_ref().ok().and_then(|v| v["query"]["pages"].as_object()).and_then(|p| p.values().find(|p| p["coordinates"][0]["lat"].is_number())) {
        let at = page["coordinates"][0]["lat"].as_f64().zip(page["coordinates"][0]["lon"].as_f64());
        return Ok(Spot { name: page["title"].as_str().unwrap_or(&whole).split(" (").next().unwrap_or_default().into(), at, zone: None });
    }
    if let Some(r) = all.iter().find(near).or(all.first()).filter(|_| simple) { return Ok(made(r)); }
    Err(match (found, told) { (Err(e), Err(_)) => e, _ => format!("There is no place called “{whole}” that I could find") })
}

fn sky(code: i64, day: bool) -> (&'static str, &'static str) {
    match code {
        0 => ("clear sky", if day { "☀️" } else { "🌙" }), 1 => ("mostly clear", if day { "🌤️" } else { "🌙" }), 2 => ("some clouds", "⛅️"), 3 => ("cloudy", "☁️"), 45 | 48 => ("foggy", "🌫️"), 51..=57 => ("drizzle", "🌦️"),
        61..=67 => ("rain", "🌧️"), 71..=77 | 85 | 86 => ("snow", "❄️"), 80..=82 => ("showers", "🌧️"), 95..=99 => ("thunderstorms", "⛈️"), _ => ("mixed weather", "🌥️"),
    }
}

fn forecast(at: (f64, f64), here: &Here, read: Read) -> Result<Value, String> {
    let url = format!("https://api.open-meteo.com/v1/forecast?latitude={:.3}&longitude={:.3}&current=temperature_2m,apparent_temperature,relative_humidity_2m,is_day,weather_code,wind_speed_10m,precipitation&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset&timezone=auto&forecast_days=16{}",
        at.0, at.1, if here.hotter() { "&temperature_unit=fahrenheit&wind_speed_unit=mph" } else { "" });
    let v = json(read(&[url]).first())?;
    if v["daily"]["time"][0].is_string() { Ok(v) } else { Err("The weather service gave no answer".into()) }
}

fn weather_told(v: &Value, name: &str, day: Day, about: About, here: &Here) -> Result<Known, String> {
    let (now, d) = (&v["current"], &v["daily"]);
    let dates: Vec<NaiveDate> = d["time"].as_array().map(|a| a.iter().filter_map(|t| t.as_str()?.parse().ok()).collect()).unwrap_or_default();
    let first = *dates.first().ok_or("The weather service gave no answer")?;
    let is = |f: &dyn Fn(NaiveDate) -> bool| dates.iter().position(|d| f(*d));
    let days: Vec<usize> = match day {
        Day::Now | Day::Today => vec![0],
        Day::Ahead(n) => is(&|d| d == first + Days::new(n)).into_iter().collect(),
        Day::On(w) => is(&|d| d.weekday() == w).into_iter().collect(),
        Day::Date(m, n) => is(&|d| (d.month(), d.day()) == (m, n)).into_iter().collect(),
        Day::Weekend => { let sunday = is(&|d| d.weekday() == Weekday::Sun).unwrap_or(0); (sunday.saturating_sub(1)..=sunday).collect() }
        Day::Week => (0..7.min(dates.len())).collect(),
    };
    if days.is_empty() { return Err("That is too far ahead for a forecast".into()); }
    let num = |k: &str, i: usize| d[k][i].as_f64();
    let deg = |n: f64| format!("{}°", { let n = n.round(); if n == 0. { 0. } else { n } }).replace('-', "−");
    let range = |i: &[usize]| { let of = |k: &str, f: fn(f64, f64) -> f64| i.iter().filter_map(|i| num(k, *i)).reduce(f); format!("{} to {}", deg(of("temperature_2m_min", f64::min).unwrap_or(0.)), deg(of("temperature_2m_max", f64::max).unwrap_or(0.))) };
    let chance = |i: usize| num("precipitation_probability_max", i).unwrap_or(0.) as i64;
    let code = |i: usize| d["weather_code"][i].as_i64().unwrap_or(-1);
    let named = |i: usize| match i { 0 => "today".to_string(), 1 => "tomorrow".into(), _ => format!("on {}", dates[i].format(if i < 7 { "%A" } else { "%-d %B" })) };
    let when = match day { Day::Now | Day::Today => "today".into(), Day::Weekend => "this weekend".into(), Day::Week => "in the next 7 days".into(), _ => named(days[0]) };
    let table: Vec<String> = (0..dates.len().min(10)).map(|i| format!("{}: {}, {}, rain {}%", dates[i].format("%a %-d %b"), range(&[i]), sky(code(i), true).0, chance(i))).collect();
    let (t, feels, light) = (now["temperature_2m"].as_f64(), now["apparent_temperature"].as_f64(), now["is_day"].as_i64() != Some(0));
    let (state, sign) = sky(now["weather_code"].as_i64().unwrap_or(-1), light);
    let t = t.ok_or("The weather service gave no answer")?;
    let top = days.iter().copied().max_by_key(|i| (chance(*i), std::cmp::Reverse(*i))).unwrap_or(0);
    let p = chance(top);
    // The weather that most of the days have; the later one of two that are as common is the worse.
    let most = days.iter().map(|i| code(*i)).max_by_key(|c| (days.iter().filter(|i| code(**i) == *c).count(), *c)).unwrap_or(-1);
    let (will, its) = sky(most, true);
    let wet = if p >= 60 { format!(", {p}% chance of rain ☔️") } else if p >= 30 { format!(", {p}% chance of rain") } else { String::new() };
    let capital = |s: &str| { let mut c = s.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect::<String>()) };
    let raining = now["weather_code"].as_i64().is_some_and(|c| (51..=67).contains(&c) || (80..=82).contains(&c) || c >= 95);
    let snowy = |c: i64| matches!(c, 71..=77 | 85 | 86);
    let say = match about {
        About::Sunrise | About::Sunset => {
            let (k, sign) = if about == About::Sunrise { ("sunrise", "🌅") } else { ("sunset", "🌇") };
            let at = d[k][days[0]].as_str().and_then(|s| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").ok()).ok_or("There is no such time for that day")?;
            format!("{} in {name} {} is at {} {sign}", capital(k), named(days[0]), here.clock(at))
        }
        About::Damp => format!("Humidity in {name} is {}% right now 💧 It's {}, {state}.", now["relative_humidity_2m"].as_f64().unwrap_or(0.), deg(t)),
        About::Wind => format!("The wind in {name} is {} {} right now 💨 It's {}, {state}.", now["wind_speed_10m"].as_f64().unwrap_or(0.).round(), if here.hotter() { "mph" } else { "km/h" }, deg(t)),
        About::Snow => match days.iter().find(|i| snowy(code(**i))) {
            _ if day == Day::Now && now["weather_code"].as_i64().is_some_and(snowy) => format!("Yes, it's snowing in {name} right now ❄️ {}.", deg(t)),
            Some(i) => format!("Yes, snow is expected in {name} {} ❄️ {}.", named(*i), range(&[*i])),
            None => format!("No snow in sight for {name} {when} {its} {}.", range(&days)),
        },
        About::Rain if day == Day::Now && raining => format!("Yes, {state} in {name} right now {sign} It's {}.", deg(t)),
        About::Rain => match p {
            60.. => format!("Yes, most likely: {p}% chance of rain in {name} {} ☔️ {}.", if days.len() > 1 { named(top) } else { when.clone() }, range(&days)),
            30.. => format!("Maybe, {p}% chance of rain in {name} {} 🌦️ {}.", if days.len() > 1 { named(top) } else { when.clone() }, range(&days)),
            _ => format!("Nope, {name} looks dry {when} {its} Only a {p}% chance of rain, {}.", range(&days)),
        },
        About::All if matches!(day, Day::Now | Day::Today) => format!("It's {} in {name} right now{}, {state} {sign} Today {}{wet}.", deg(t), feels.filter(|f| (f - t).abs() >= 2.).map(|f| format!(" (feels like {})", deg(f))).unwrap_or_default(), range(&[0])),
        About::All => format!("{name} {when}: {}, {will} {its}{}.", range(&days), if days.len() > 1 && p >= 30 { format!(" Rain most likely {} ({p}%)", named(top)) } else { wet }),
    };
    let say = say.replace("☔️.", "☔️");
    let local = now["time"].as_str().unwrap_or_default().replace('T', " ");
    Ok(Known { more: format!("Now ({local} there): {}, feels like {}, {state}, humidity {}%, wind {}.\n{}", deg(t), deg(feels.unwrap_or(t)), now["relative_humidity_2m"], now["wind_speed_10m"], table.join("\n")), say, from: "open-meteo.com" })
}

fn time_told(all: &[(String, i32)], here: &Here) -> Option<Known> {
    let own = here.now.offset().local_minus_utc();
    let one = |(name, off): &(String, i32)| -> Option<(String, String)> {
        let there = here.now.with_timezone(&FixedOffset::east_opt(*off)?);
        let day = match there.date_naive().cmp(&here.now.date_naive()) { std::cmp::Ordering::Equal => String::new(), std::cmp::Ordering::Greater => " tomorrow".into(), std::cmp::Ordering::Less => " yesterday".into() };
        let gap = (off - own).unsigned_abs() / 60;
        let long = match (gap / 60, gap % 60) { (0, m) => format!("{m} minutes"), (1, 0) => "1 hour".into(), (h, 0) => format!("{h} hours"), (h, 30) => format!("{h}½ hours"), (h, m) => format!("{h} hours {m} minutes") };
        let gap = if gap == 0 { "same time as you".into() } else { format!("{long} {} you", if *off > own { "ahead of" } else { "behind" }) };
        Some((format!("{}{day} in {name}", here.clock(there)), gap))
    };
    let told: Vec<_> = all.iter().filter_map(one).collect();
    let hour = here.now.with_timezone(&FixedOffset::east_opt(all.first()?.1)?).hour();
    let sign = match hour { 5..=7 => "🌅", 8..=17 => "☀️", 18..=20 => "🌆", _ => "🌙" };
    let say = match &told[..] { [] => return None, [(t, gap)] => format!("It's {t}, {gap} {sign}"), more => format!("It's {} 🕐", more.iter().map(|m| m.0.clone()).collect::<Vec<_>>().join(", ")) };
    Some(Known { say, more: String::new(), from: "" })
}

fn rate_told(v: &Value, amount: f64, from: &str, to: &str) -> Option<Known> {
    let r = v.as_array()?.iter().find(|r| r["quote"].as_str() == Some(to))?;
    let (rate, day) = (r["rate"].as_f64().filter(|r| *r > 0.)?, r["date"].as_str()?.parse::<NaiveDate>().ok()?);
    let one = format!("1 {from} = {}", sum(rate, to));
    let day = day.format("%-d %b");
    let say = if amount == 1. { format!("{one} (rate of {day}) 💱") } else { format!("{} is about {} 💱 ({one}, rate of {day})", sum(amount, from), sum(amount * rate, to)) };
    Some(Known { say, more: String::new(), from: "frankfurter.dev" })
}

/// The answer, from the service that knows it.
pub fn answer(ask: &Ask, here: &Here, read: Read) -> Result<Known, String> {
    match ask {
        Ask::Weather { place, day, about } => {
            let s = spot(place, here, read)?;
            weather_told(&forecast(s.at.ok_or("I could not find that place")?, here, read)?, &s.name, *day, *about, here)
        }
        Ask::Time { place } => {
            let mut own: Vec<(String, i32)> = vec![];
            for z in zones(place) {
                if let Some(off) = z.zone.as_deref().and_then(offset) { if own.len() < 4 && own.iter().all(|(_, o)| *o != off) { own.push((z.name, off)); } }
            }
            if own.is_empty() {
                let s = spot(place, here, read)?;
                let off = match s.zone.as_deref().and_then(offset) { Some(o) => o, None => forecast(s.at.ok_or("I could not find that place")?, here, read)?["utc_offset_seconds"].as_i64().ok_or("The time there is not known")? as i32 };
                own.push((s.name, off));
            }
            time_told(&own, here).ok_or_else(|| "The time there is not known".into())
        }
        Ask::Money { amount, from, to } => rate_told(&json(read(&[format!("https://api.frankfurter.dev/v2/rates?base={from}&quotes={to}")]).first())?, *amount, from, to).ok_or_else(|| format!("There is no rate from {from} to {to}")),
        Ask::Coin { amount, coin, to } => {
            let v = json(read(&[format!("https://api.coinbase.com/v2/prices/{coin}-{to}/spot")]).first())?;
            let each: f64 = v["data"]["amount"].as_str().and_then(|a| a.parse().ok()).filter(|a| *a > 0.).ok_or("There is no price for that")?;
            let name = COINS.iter().find(|c| c.0 == *coin).map_or(*coin, |c| c.1);
            let n = grouped(*amount, if amount.fract() == 0. { 0 } else { 4 }, false);
            Ok(Known { say: format!("{} {name} is {} right now 🪙", if n.contains('.') { n.trim_end_matches('0') } else { &n }, sum(amount * each, to)), more: String::new(), from: "coinbase.com" })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    fn here(country: &str) -> Here { Here { country: country.into(), now: DateTime::parse_from_rfc3339("2026-12-24T14:05:00+05:30").unwrap() } }
    fn asked(text: &str) -> Option<Ask> { ask(text, &here("in")) }

    #[test]
    fn questions_about_the_weather() {
        let w = |place: &str, day, about| Some(Ask::Weather { place: place.into(), day, about });
        for (text, want) in [
            ("What's the weather in Delhi?", w("delhi", Day::Now, About::All)), ("weather new york", w("new york", Day::Now, About::All)), ("delhi's weather", w("delhi", Day::Now, About::All)),
            ("hows the weather in goa right now", w("goa", Day::Now, About::All)), ("weather in Paris, Texas tomorrow", w("paris, texas", Day::Ahead(1), About::All)), ("goa weather this weekend", w("goa", Day::Weekend, About::All)),
            ("will it rain in mumbai tomorrow", w("mumbai", Day::Ahead(1), About::Rain)), ("is it raining in London", w("london", Day::Now, About::Rain)), ("do i need an umbrella in the hague today", w("hague", Day::Today, About::Rain)),
            ("how hot is it in dubai", w("dubai", Day::Now, About::All)), ("temperature in isle of man on friday", w("isle of man", Day::On(Weekday::Fri), About::All)), ("weather in goa on 27th december", w("goa", Day::Date(12, 27), About::All)),
            ("weather in goa dec 27", w("goa", Day::Date(12, 27), About::All)), ("when is sunset in goa tomorrow", w("goa", Day::Ahead(1), About::Sunset)), ("Will it snow in Oslo this week?", w("oslo", Day::Week, About::Snow)), ("what is the humidity in chennai", w("chennai", Day::Now, About::Damp)),
            ("weather in delhi for the next 5 days", w("delhi", Day::Week, About::All)), ("the day after tomorrow weather in pune", w("pune", Day::Ahead(2), About::All)),
        ] { assert_eq!(asked(text), want, "{text}"); }
        for other in ["what is the weather", "weather here", "weather in my city", "what is a rain forest", "hot wheels price", "what should i wear in delhi today", "open weather app in delhi and send it to mom", "how hot is the sun", "who sang purple rain", "best time to visit goa", "is it hot"] { assert_eq!(asked(other), None, "{other}"); }
    }
    #[test]
    fn questions_about_the_time_and_about_money() {
        for (text, place) in [("what time is it in London?", "london"), ("time in new york right now", "new york"), ("tokyo time", "tokyo"), ("current time in the us", "us"), ("what's the time in Paris, Texas", "paris, texas")] { assert_eq!(asked(text), Some(Ask::Time { place: place.into() }), "{text}"); }
        for other in ["what time is it", "screen time in goa", "what time does the match start in london", "time table", "set a timer for 5 minutes", "best time to visit goa", "how much time to delhi"] { assert_eq!(asked(other), None, "{other}"); }
        let m = |amount, from, to| Some(Ask::Money { amount, from, to });
        for (text, want) in [("100 usd in inr", m(100., "USD", "INR")), ("$100 in rupees", m(100., "USD", "INR")), ("how much is 5k euros", m(5000., "EUR", "INR")), ("dollar rate today", m(1., "USD", "INR")), ("usd to inr", m(1., "USD", "INR")), ("convert 1,500 Canadian dollars to US dollars", m(1500., "CAD", "USD")),
            ("how many rupees is 20 pounds", m(20., "GBP", "INR")), ("2.5 lakh rupees in usd", m(250000., "INR", "USD")), ("What is the euro to dollar exchange rate?", m(1., "EUR", "USD")), ("₹500 in $", m(500., "INR", "USD")),
            ("bitcoin price", Some(Ask::Coin { amount: 1., coin: "BTC", to: "INR" })), ("how much is 0.5 eth in usd", Some(Ask::Coin { amount: 0.5, coin: "ETH", to: "USD" })), ("btc to eur", Some(Ask::Coin { amount: 1., coin: "BTC", to: "EUR" }))] { assert_eq!(asked(text), want, "{text}"); }
        for other in ["what is bitcoin", "5 pounds in kg", "buy a 100 dollar gift card", "gold rate today", "send 500 rupees to mom", "500 rupees", "rupee rate", "petrol price in delhi", "price of iphone 17 in dollars"] { assert_eq!(asked(other), None, "{other}"); }
    }
    #[test]
    fn numbers_as_people_write_them() {
        assert_eq!([sum(7812345.4, "INR"), sum(1299.5, "USD"), sum(90.234, "INR"), sum(0.01108, "USD"), sum(367.25, "AED"), sum(50., "EUR"), sum(123456789., "INR"), sum(100000., "GBP")], ["₹78,12,345", "$1,300", "₹90.23", "$0.0111", "AED 367.25", "€50", "₹12,34,56,789", "£100,000"]);
        assert_eq!([grouped(-1234.5, 1, false), grouped(999., 0, true), grouped(1000., 0, true), grouped(-0.001, 0, false)], ["−1,234.5", "999", "1,000", "0"]);
        let t = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap().and_hms_opt(15, 5, 0).unwrap();
        assert_eq!([here("in").clock(t), here("de").clock(t), here("us").clock(t - chrono::Duration::hours(15))], ["3:05 PM", "15:05", "12:05 AM"]);
    }
    #[test]
    fn a_place_is_the_one_that_is_meant() {
        let run = |place: &str, country: &str, geo: Value, wiki: Value| {
            let seen = RefCell::new(vec![]);
            let got = spot(place, &here(country), &|urls| { seen.borrow_mut().extend(urls.to_vec()); vec![Ok(Got { url: String::new(), body: geo.to_string() }), Ok(Got { url: String::new(), body: wiki.to_string() })] });
            for url in seen.borrow().iter() { crate::net::navigation::normalize_url(url).unwrap(); }
            got.map(|s| (s.name, s.at.unwrap()))
        };
        let geo = |all: &[(&str, &str, &str, f64, u64)]| json!({ "results": all.iter().map(|(n, c, code, lat, p)| json!({ "name": n, "country": c, "country_code": code, "latitude": lat, "longitude": 1.0, "population": p, "timezone": "Asia/Kolkata" })).collect::<Vec<_>>() });
        let wiki = |title: &str, lat: f64| json!({ "query": { "pages": { "7": { "title": title, "coordinates": [{ "lat": lat, "lon": 1 }] } } } });
        let none = json!({ "query": { "pages": { "-1": { "missing": "" } } } });
        // Its own name and big; of two such places the one at home.
        assert_eq!(run("pune", "in", geo(&[("Pune", "India", "IN", 18.5, 3_000_000)]), none.clone()).unwrap(), ("Pune".into(), (18.5, 1.)));
        assert_eq!(run("hyderabad", "in", geo(&[("Hyderabad", "Pakistan", "PK", 25.4, 1_900_000), ("Hyderabad", "India", "IN", 17.4, 1_800_000)]), none.clone()).unwrap().1 .0, 17.4);
        assert_eq!(run("lyon", "in", geo(&[("Lyon", "France", "FR", 45.7, 520_000)]), none.clone()).unwrap().0, "Lyon, France");
        // "Goa" is no Genoa, and "bangalore" no small town in another country.
        assert_eq!(run("goa", "in", geo(&[("Genoa", "Italy", "IT", 44.4, 580_000)]), wiki("Goa", 15.4)).unwrap(), ("Goa".into(), (15.4, 1.)));
        assert_eq!(run("bangalore", "in", geo(&[("Bangalore Town", "Pakistan", "PK", 24.8, 0)]), wiki("Bengaluru", 12.9)).unwrap().0, "Bengaluru");
        assert_eq!(run("paris, texas", "in", geo(&[("Paris", "France", "FR", 48.8, 2_100_000)]), wiki("Paris, Texas", 33.6)).unwrap().0, "Paris, Texas");
        assert_eq!(run("tiny", "in", geo(&[("Tiny", "Canada", "CA", 44.6, 0), ("Tiny", "India", "IN", 20., 12)]), none.clone()).unwrap(), ("Tiny".into(), (20., 1.)));
        assert!(run("forgot my keys", "in", json!({}), none).unwrap_err().contains("no place called “Forgot My Keys”"));
    }
    #[test]
    fn the_weather_is_told_in_a_line() {
        let dates: Vec<String> = (24..32).map(|d| format!("2026-12-{d}")).collect();
        let v = json!({ "utc_offset_seconds": 19800, "current": { "time": "2026-12-24T14:00", "temperature_2m": 29.4, "apparent_temperature": 33.1, "relative_humidity_2m": 64, "is_day": 1, "weather_code": 0, "wind_speed_10m": 12.2, "precipitation": 0.0 },
            "daily": { "time": dates, "weather_code": [0, 61, 1, 1, 3, 3, 0, 71], "temperature_2m_max": [32.2, 28.0, 31.0, 30.6, 30., 30., 30., -0.2], "temperature_2m_min": [21.4, 20.5, 19.0, 18.0, 18., 18., 18., -6.4], "precipitation_probability_max": [2, 80, 10, 45, 5, 5, 5, 90],
                "sunrise": vec!["2026-12-24T06:58"; 8], "sunset": vec!["2026-12-24T18:09"; 8] } });
        let say = |day, about| weather_told(&v, "Goa", day, about, &here("in")).map_or_else(|e| e, |k| k.say);
        for (day, about, want) in [
            (Day::Now, About::All, "It's 29° in Goa right now (feels like 33°), clear sky ☀️ Today 21° to 32°."), (Day::Ahead(1), About::All, "Goa tomorrow: 21° to 28°, rain 🌧️, 80% chance of rain ☔️"),
            (Day::Ahead(1), About::Rain, "Yes, most likely: 80% chance of rain in Goa tomorrow ☔️ 21° to 28°."), (Day::Now, About::Rain, "Nope, Goa looks dry today ☀️ Only a 2% chance of rain, 21° to 32°."), (Day::Weekend, About::Rain, "Maybe, 45% chance of rain in Goa on Sunday 🌦️ 18° to 31°."),
            (Day::Weekend, About::All, "Goa this weekend: 18° to 31°, mostly clear 🌤️ Rain most likely on Sunday (45%)."), (Day::On(Weekday::Mon), About::All, "Goa on Monday: 18° to 30°, cloudy ☁️."), (Day::Date(12, 31), About::Snow, "Yes, snow is expected in Goa on 31 December ❄️ −6° to 0°."),
            (Day::Now, About::Sunset, "Sunset in Goa today is at 6:09 PM 🌇"), (Day::Now, About::Damp, "Humidity in Goa is 64% right now 💧 It's 29°, clear sky."), (Day::Date(1, 20), About::All, "That is too far ahead for a forecast"),
        ] { assert_eq!(say(day, about), want); }
        let more = weather_told(&v, "Goa", Day::Now, About::All, &here("in")).unwrap().more;
        assert!(more.contains("Fri 25 Dec: 21° to 28°, rain, rain 80%") && more.starts_with("Now (2026-12-24 14:00 there): 29°"), "{more}");
        assert!(weather_told(&json!({}), "Goa", Day::Now, About::All, &here("in")).is_err());
    }
    #[test]
    fn the_time_elsewhere() {
        let say = |all: &[(&str, i32)]| time_told(&all.iter().map(|(n, o)| (n.to_string(), *o)).collect::<Vec<_>>(), &here("in")).unwrap().say;
        assert_eq!(say(&[("London", 0)]), "It's 8:35 AM in London, 5½ hours behind you ☀️");
        assert_eq!(say(&[("Tokyo", 32400)]), "It's 5:35 PM in Tokyo, 3½ hours ahead of you ☀️");
        assert_eq!(say(&[("Honolulu", -36000)]), "It's 10:35 PM yesterday in Honolulu, 15½ hours behind you 🌙");
        assert_eq!(say(&[("Kathmandu", 20700)]), "It's 2:20 PM in Kathmandu, 15 minutes ahead of you ☀️");
        assert_eq!(say(&[("New York", -18000), ("Los Angeles", -28800)]), "It's 3:35 AM in New York, 12:35 AM in Los Angeles 🕐");
        let (table, countries) = ("# c\nGB\t+513030-0000731\tEurope/London\nJP\t+353916+1394441\tAsia/Tokyo\nUS\t+404251-0740023\tAmerica/New_York\tEast\nUS\t+340308-1181434\tAmerica/Los_Angeles\tPacific\nIN\t+2232+08822\tAsia/Kolkata", "GB\tBritain (UK)\nJP\tJapan\nUS\tUnited States\nIN\tIndia");
        let names = |p: &str| zones_in(p, table, countries).into_iter().map(|s| s.name).collect::<Vec<_>>();
        assert_eq!([names("japan"), names("usa"), names("new york"), names("uk"), names("goa")], [vec!["Tokyo"], vec!["New York", "Los Angeles"], vec!["New York"], vec!["London"], vec![]]);
        let at = |p: &str| zones_in(p, table, countries)[0].at.unwrap();
        assert!((at("london").0 - 51.508).abs() < 0.01 && (at("london").1 + 0.125).abs() < 0.01 && (at("india").1 - 88.366).abs() < 0.01);
        #[cfg(target_os = "macos")]
        assert_eq!((offset("Asia/Tokyo"), offset("Asia/Kolkata"), offset("../../etc/hosts"), offset("Nowhere")), (Some(32400), Some(19800), None, None));
    }
    #[test]
    fn what_money_is_worth() {
        let read = |body: Value| move |urls: &[String]| { assert!(urls[0].starts_with("https://")); vec![Ok(Got { url: String::new(), body: body.to_string() })] };
        let rates = read(json!([{ "date": "2026-12-23", "base": "USD", "quote": "INR", "rate": 90.234 }]));
        let say = |amount| answer(&Ask::Money { amount, from: "USD", to: "INR" }, &here("in"), &rates).unwrap().say;
        assert_eq!([say(1.), say(100.)], ["1 USD = ₹90.23 (rate of 23 Dec) 💱", "$100 is about ₹9,023 💱 (1 USD = ₹90.23, rate of 23 Dec)"]);
        assert!(answer(&Ask::Money { amount: 1., from: "USD", to: "EUR" }, &here("in"), &rates).is_err());
        let coin = read(json!({ "data": { "amount": "7812345.4", "base": "BTC", "currency": "INR" } }));
        assert_eq!(answer(&Ask::Coin { amount: 0.5, coin: "BTC", to: "INR" }, &here("in"), &coin).unwrap().say, "0.5 Bitcoin is ₹39,06,173 right now 🪙");
        assert_eq!(answer(&Ask::Coin { amount: 1., coin: "BTC", to: "INR" }, &here("in"), &|_| vec![Err("nobody answered".into())]).unwrap_err(), "nobody answered");
    }
}
