//! Reading from the web without a browser, for questions that need none. It goes through the system's
//! curl and says what it is: no cookies, no account, no key, and nothing that was read is kept.
//! Only what anybody can open is read: https, a public name, and no computer nearby behind it.
use crate::platform::command;
use std::{net::IpAddr, process::Command, sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst}, thread, time::{Duration, Instant}};

/// What was at an address, and where that was in the end.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Got {
    pub url: String,
    pub body: String,
}

/// More than any page to read has. The rest of a longer one is left out.
const MOST: usize = 4 << 20;
const NAME: &str = concat!("Openfall/", env!("CARGO_PKG_VERSION"));

/// Is this the address of a computer that anybody can reach? A public name may lead to one at home.
pub(crate) fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            !(v4.is_private() || v4.is_loopback() || v4.is_link_local() || v4.is_multicast() || v4.is_broadcast() || a == 0 || a >= 240 || a == 100 && (64..128).contains(&b) || a == 198 && (18..20).contains(&b))
        }
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => public(v4.into()),
            None => !(v6.is_loopback() || v6.is_unspecified() || v6.is_multicast() || v6.segments()[0] & 0xfe00 == 0xfc00 || v6.segments()[0] & 0xffc0 == 0xfe80),
        },
    }
}

fn quoted(s: &str) -> String { format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")) }

/// What curl is told, by way of its input: the words that are looked for stand in the address.
fn told(url: &str, time: Duration) -> String {
    let mut out = format!("url = {}\nsilent\nlocation\nmax-redirs = 5\nproto = \"=https\"\nproto-redir = \"=https\"\nconnect-timeout = 3\nmax-time = {:.1}\nuser-agent = {}\nheader = \"accept-language: {}\"\n",
        quoted(url), time.as_secs_f64(), quoted(NAME), super::navigation::languages());
    // A redirect has not passed the host check.
    if crate::keep_out::rules().sites() { out = out.replace("\nlocation\n", "\n"); }
    // The one that comes with Windows cannot always unpack.
    if cfg!(not(windows)) { out.push_str("compressed\n"); }
    out + "write-out = \"%{stderr}%{http_code} %{remote_ip} %{content_type}\\n%{url_effective}\"\n"
}

/// What it says of how it went: the page may be read when this gives its address.
fn went(says: &str, proxy: bool) -> Result<String, String> {
    let (first, url) = says.rsplit_once('\n').ok_or("nobody answered")?;
    let mut parts = first.lines().last().unwrap_or_default().split_whitespace();
    let (code, ip, kind) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    if code == "000" { return Err("nobody answered".into()); }
    if !proxy && !ip.trim_matches(['[', ']']).parse().is_ok_and(public) { return Err("that is not on the open web".into()); }
    let url = super::navigation::normalize_url(url.trim())?;
    match code {
        "200" => (),
        "404" | "410" => return Err("there is no such page".into()),
        // Asked not to read it, or not so often: that is respected.
        _ => return Err(format!("{} does not let programs read it", url.host)),
    }
    let kind = kind.to_lowercase();
    if !(kind.is_empty() || kind.starts_with("text/") || kind.contains("json") || kind.contains("xml")) { return Err("that is a file, not a page".into()); }
    Ok(url.url)
}

/// Text in the letters of today. What is no UTF-8 is mostly the old Western set.
fn text(bytes: Vec<u8>) -> String {
    match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) if e.utf8_error().valid_up_to() + 4 > e.as_bytes().len() || e.as_bytes().len() >= MOST => String::from_utf8_lossy(e.as_bytes()).into_owned(),
        Err(e) => e.into_bytes().into_iter().map(char::from).collect(),
    }
}

fn get(url: &str, time: Duration, stop: &dyn Fn() -> bool) -> Result<Got, String> {
    let url = super::navigation::normalize_url(url)?.url;
    crate::keep_out::rules().url(&url)?;
    if !super::search::readable(&url) { return Err(format!("{} does not let programs read it", super::search::site(&url))); }
    let mut c = Command::new("curl");
    // Its own settings of the person are not meant for this.
    c.args(["-q", "--globoff", "--config", "-"]);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x08000000);
    let ran = command::run_on(&mut c, told(&url, time).as_bytes(), time + Duration::from_millis(300), MOST, stop).map_err(|_| "curl is not on this computer")?;
    if ran.code.is_none() { return Err("it did not come in time".into()); }
    let proxy = ["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"].iter().any(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty()));
    Ok(Got { url: went(&String::from_utf8_lossy(&ran.err), proxy)?, body: text(ran.out) })
}

/// What is at these addresses, all at the same time, in the same order. Once `enough` of them are there
/// the others have only a moment left: the slowest page is seldom the one with the answer.
pub fn all(urls: &[String], time: Duration, enough: usize, stop: &dyn Fn() -> bool) -> Vec<Result<Got, String>> {
    let (over, good, begun) = (AtomicBool::new(false), AtomicUsize::new(0), Instant::now());
    thread::scope(|s| {
        let runs: Vec<_> = urls.iter().map(|url| s.spawn(|| { let got = get(url, time, &|| over.load(SeqCst)); good.fetch_add(usize::from(got.is_ok()), SeqCst); got })).collect();
        let mut last = None;
        while runs.iter().any(|r| !r.is_finished()) {
            if good.load(SeqCst) >= enough { last.get_or_insert_with(Instant::now); }
            if stop() || last.is_some_and(|t: Instant| t.elapsed() > Duration::from_millis(120)) { over.store(true, SeqCst); }
            thread::sleep(Duration::from_millis(if begun.elapsed() < Duration::from_millis(50) { 2 } else { 8 }));
        }
        runs.into_iter().map(|r| r.join().unwrap_or_else(|_| Err("it did not work".into()))).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_open_web_is_read() {
        for ip in ["142.250.1.1", "1.1.1.1", "2606:4700::1111", "100.128.0.1", "172.32.0.1", "::ffff:8.8.8.8"] { assert!(public(ip.parse().unwrap()), "{ip}"); }
        for ip in ["127.0.0.1", "10.1.2.3", "192.168.1.1", "172.16.0.1", "169.254.169.254", "0.0.0.0", "100.100.1.1", "198.18.0.1", "224.0.0.1", "255.255.255.255", "::1", "::", "fe80::1", "fd00::1", "::ffff:192.168.1.1", "::ffff:127.0.0.1"] {
            assert!(!public(ip.parse().unwrap()), "{ip}");
        }
        let ok = "200 93.184.216.34 text/html; charset=UTF-8\nhttps://news.site.com/today";
        assert_eq!(went(ok, false).unwrap(), "https://news.site.com/today");
        for (says, why) in [("200 192.168.1.1 text/html\nhttps://router.site.com/", "open web"), ("200  text/html\nhttps://a.site.com/", "open web"), ("403 1.1.1.1 text/html\nhttps://shop.site.com/x", "does not let programs"),
            ("404 1.1.1.1 text/html\nhttps://a.site.com/x", "no such page"), ("200 1.1.1.1 application/pdf\nhttps://a.site.com/x.pdf", "a file"), ("000  \nhttps://a.site.com/", "nobody answered"), ("", "nobody answered"),
            ("200 1.1.1.1 text/html\nhttp://a.site.com/", "https"), ("200 1.1.1.1 text/html\nhttps://10.0.0.1/", "not a valid")] {
            assert!(went(says, false).unwrap_err().contains(why), "{says}");
        }
        // Behind a proxy that is the computer which answers.
        assert!(went("200 10.0.0.5 text/html\nhttps://news.site.com/", true).is_ok());
        for bad in ["http://a.site.com/", "https://localhost/", "https://192.168.1.1/", "https://printer.local/", "file:///etc/hosts", "https://me:pw@a.site.com/", "https://a.site.com:8443/", "https://www.google.com/search?q=a", "https://news.google.com/"] {
            assert!(get(bad, Duration::from_secs(1), &|| panic!("asked")).is_err(), "{bad}");
        }
    }
    #[test]
    fn it_says_what_it_is_and_keeps_the_words_to_itself() {
        let told = told("https://find.site.com/?q=my+words", Duration::from_millis(2500));
        assert!(told.contains("url = \"https://find.site.com/?q=my+words\"\n") && told.contains("max-time = 2.5\n") && told.contains(&format!("user-agent = \"{NAME}\"")), "{told}");
        assert!(told.contains("proto = \"=https\"") && told.contains("proto-redir = \"=https\"") && !told.to_lowercase().contains("cookie") && !told.to_lowercase().contains("mozilla"));
        // No address can add a line of its own.
        assert_eq!(quoted("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert!(super::super::navigation::normalize_url("https://a.site.com/\nproxy = x").is_err());
    }
    #[test]
    fn old_letters_are_read_as_well() {
        assert_eq!(text("Café ₹5".into()), "Café ₹5");
        assert_eq!(text(vec![b'C', b'a', b'f', 0xE9, b' ', b'i', b's', b' ', b'o', b'p', b'e', b'n']), "Café is open");
        // Cut in the middle of a letter.
        assert_eq!(text("Preis: 5 €".as_bytes()[..11].to_vec()).chars().take(9).collect::<String>(), "Preis: 5 ");
    }
}
