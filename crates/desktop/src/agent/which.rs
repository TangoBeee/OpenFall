//! Which of some things that stand together does a request mean: all of them, the first two, all but
//! number 9, those whose address says "api"? Told from the words of the request and from the names and
//! addresses of the things, without a model. Where that is not certain nobody guesses: each is read then.
use super::guard::{DEEDS, READS};
use std::collections::BTreeSet;

/// Words for such things.
const THING: &[&str] = &["pr", "prs", "request", "requests", "mr", "mrs", "issue", "issues", "ticket", "tickets", "link", "links", "url", "urls", "doc", "docs", "document", "documents", "form", "forms", "invite", "invites", "invitation", "invitations", "article", "articles", "video", "videos", "repo", "repos",
    "sheet", "sheets", "page", "pages", "one", "ones", "wale", "wala", "wali"];
/// Words that say nothing about which ones.
const PLAIN: &[&str] = &["the", "a", "an", "one", "ones", "pr", "prs", "pull", "request", "requests", "mr", "mrs", "merge", "number", "numbers", "no", "nr", "num", "link", "links", "url", "urls", "issue", "issues", "ticket", "tickets", "for", "about", "of", "those", "these", "them", "and", "or", "also", "nor", "wale", "wala", "wali", "ko",
    "invite", "invites", "video", "videos", "article", "articles", "page", "pages", "github", "gitlab", "bitbucket", "jira", "google", "youtube", "notion", "slack", "open", "new", "recent", "latest", "newest", "last", "first"];
/// Here the words about them begin: "the", "all", "these", "Ana's".
const BEGIN: &[&str] = &["the", "these", "those", "this", "that", "all", "every", "each", "both", "some", "any", "my", "our", "your", "her", "his", "their", "'s", "of", "saare", "sab", "sabhi", "sare", "ye", "yeh", "un", "in", "to", "at", "through", "into", "with"];
/// And here they end.
const STOP: &[&str] = &["from", "in", "at", "on", "by", "with", "without", "that", "which", "who", "whose", "if", "unless", "because", "since", "as", "please", "then", "now", "to", "when", "while", "until", "after", "before", "so", "but"];
/// "The last 2 messages", "in the last 3 days".
const OTHER: &[&str] = &["message", "messages", "mail", "mails", "email", "emails", "chat", "chats", "day", "days", "week", "weeks", "hour", "hours", "minute", "minutes", "month", "months", "time", "times", "comment", "comments"];
const EXCEPT: &[&[&str]] = &[&["except"], &["excluding"], &["besides"], &["but", "not"], &["apart", "from"], &["other", "than"], &["all", "but"], &["everything", "but"], &["skip"], &["skipping"], &["leave", "out"], &["leaving", "out"], &["ignore"]];

/// Things that go by a number of their own.
const NUMBERED: &[&str] = &["pr", "prs", "mr", "mrs", "request", "requests", "issue", "issues", "ticket", "tickets", "bug", "bugs"];
const FIRST: &[&str] = &["first", "top", "pehle", "pahle", "pehla", "pahla"];
const LAST: &[&str] = &["last", "bottom", "aakhri", "akhri"];

/// The words of a request. Whose something is counts as "'s", and "#14" as "nr 14".
fn plainly(request: &str) -> Vec<String> {
    let text = request.to_lowercase().replace('’', "'");
    let mut told = String::with_capacity(text.len() + 8);
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() { if c == '#' && rest.peek().is_some_and(char::is_ascii_digit) { told.push_str(" nr ") } else { told.push(c) } }
    told.split(|c: char| !c.is_alphanumeric() && c != '\'').map(|w| w.trim_matches('\'')).filter(|w| !w.is_empty())
        .map(|w| if w.ends_with("'s") { "'s".into() } else { w.replace('\'', "") }).collect()
}
fn digits(x: &str) -> bool { (1..10).contains(&x.len()) && x.bytes().all(|b| b.is_ascii_digit()) }
/// The numbers by which a request names single things, as in "PRs 9 and 14" or "#77", and not how many of
/// them: "2 PRs". `loose`: also where no word says so, as in "approve 9 and 14".
fn numbers(w: &[&str], loose: bool) -> Vec<String> {
    let at = |i: usize| w.get(i).copied().unwrap_or_default();
    let and = |x: &str| matches!(x, "and" | "aur" | "n" | "or");
    let tells = |x: &str| matches!(x, "number" | "numbers" | "no" | "num");
    let about = w.iter().any(|x| NUMBERED.contains(x));
    // Where the last one of them stood, and whether a word said of the first that it is one.
    let (mut out, mut run) = (vec![], None::<(usize, bool)>);
    for i in 0..w.len() {
        let before = if i > 0 { w[i - 1] } else { "" };
        let follows = run.filter(|(k, _)| k + 1 == i || k + 2 == i && and(before));
        let value = if digits(w[i]) { w[i].to_string() } else if follows.is_some() || NUMBERED.contains(&before) { match count(w[i]).filter(|n| *n > 1) { Some(n) => n.to_string(), None => continue } } else { continue };
        let listed = digits(at(i + 1)) || and(at(i + 1)) && digits(at(i + 2));
        let more = matches!(at(i + 1), "other" | "others" | "more" | "of") || OTHER.contains(&at(i + 1));
        let counts = more || FIRST.contains(&before) || LAST.contains(&before) || matches!(before, "these" | "those" | "all" | "any") || !listed && w[i + 1..].iter().take(3).any(|x| THING.contains(x));
        // "Ticket ENG 14".
        let key = i > 1 && NUMBERED.contains(&w[i - 2]) && before.len() < 6 && !STOP.contains(&before) && !PLAIN.contains(&before) && before.chars().all(char::is_alphabetic);
        let said = NUMBERED.contains(&before) || before == "nr" || about && (tells(before) || tells(at(i + 1))) || key;
        if said && !more || follows.is_some_and(|(_, said)| !more && !(said && THING.contains(&at(i + 1)))) || loose && !counts {
            run = Some((i, said || follows.is_some_and(|f| f.1)));
            out.push(value);
        }
    }
    out
}
/// The numbers and keys by which a request names single things: "PRs 9 and 14", "#77", "ENG-14".
pub fn ids(request: &str) -> Vec<String> {
    let said = plainly(request);
    let mut out = numbers(&said.iter().map(String::as_str).collect::<Vec<_>>(), false);
    for t in request.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '"')).map(|t| t.trim_matches(|c: char| !c.is_alphanumeric())) {
        if let Some((_, n)) = t.split_once('-').filter(|(a, n)| (2..=10).contains(&a.len()) && a.bytes().all(|c| c.is_ascii_uppercase()) && digits(n)) {
            out.retain(|o| o != n);
            out.push(t.to_lowercase());
        }
    }
    let mut seen = BTreeSet::new();
    out.retain(|o| seen.insert(o.clone()));
    out
}
/// What an address says of the one thing it leads to: its parts that have a digit, and the number of a key
/// such as "ENG-14".
fn marks(to: &str) -> Vec<String> {
    let to = to.split('#').next().unwrap_or_default().to_lowercase();
    to.split_once("://").map_or(to.as_str(), |a| a.1).split(['/', '?', '&', '=']).skip(1).filter(|p| p.chars().any(|c| c.is_ascii_digit())).flat_map(|p| {
        let number = p.rsplit_once('-').filter(|(a, n)| digits(n) && a.len() <= 10 && a.chars().all(char::is_alphabetic)).map(|k| k.1.to_string());
        [Some(p.to_string()), number]
    }).flatten().collect()
}
/// Does an address lead to the thing with this number or key?
pub fn has(to: &str, id: &str) -> bool { marks(to).iter().any(|m| m == id) }
/// Does a request say which one it means by its number or its place, so that code can tell?
pub fn points(request: &str) -> bool {
    let said = plainly(request);
    !ids(request).is_empty() || said.iter().any(|x| FIRST.contains(&x.as_str()) || LAST.contains(&x.as_str())) && said.iter().any(|x| THING.contains(&x.as_str()))
}
/// Is that all it says: what to do, and the numbers of the things?
pub fn bare(request: &str) -> bool {
    let (said, ids) = (plainly(request), ids(request));
    said.iter().map(String::as_str).all(|x| deed(x) || THING.contains(&x) || PLAIN.contains(&x) || NUMBERED.contains(&x) || ids.iter().any(|id| id.split('-').any(|p| p == x)) || count(x).is_some_and(|n| ids.contains(&n.to_string()))
        || matches!(x, "please" | "can" | "could" | "you" | "just" | "now" | "nr" | "me" | "hey" | "ok" | "okay" | "aur" | "kar" | "do" | "karo" | "karna" | "kardo" | "de" | "go" | "to" | "all" | "both" | "it"))
}
fn count(x: &str) -> Option<usize> { ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"].iter().position(|k| *k == x).map(|i| i + 1).or_else(|| x.parse().ok()).filter(|k| (1..=50).contains(k)) }
fn deed(x: &str) -> bool { DEEDS.iter().any(|d| d.contains(&x)) }

/// The things, by the words of their names and addresses and by the numbers in their addresses. `falls`: the
/// newest stands at the top, so that "the last two" are the first two there.
struct Things { words: Vec<BTreeSet<String>>, ids: Vec<Vec<String>>, falls: bool }
impl Things {
    fn new(all: &[(String, String)]) -> Things {
        let ids: Vec<Vec<String>> = all.iter().map(|a| marks(&a.1)).collect();
        let last: Vec<u64> = ids.iter().filter_map(|m| m.iter().rev().find_map(|m| m.parse().ok())).collect();
        Things { words: all.iter().map(|(name, to)| format!("{name} {to}").to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()).collect(), falls: last.len() == all.len() && last.len() > 2 && last.windows(2).all(|p| p[0] > p[1]), ids }
    }
    fn len(&self) -> usize { self.ids.len() }
    /// Those that go by this word or number.
    fn by(&self, x: &str) -> Vec<usize> {
        let number = x.starts_with(|c: char| c.is_ascii_digit());
        (0..self.len()).filter(|&k| if number { self.ids[k].iter().any(|m| m == x) } else { self.words[k].iter().any(|t| t == x || t.strip_suffix('s') == Some(x) || x.strip_suffix('s') == Some(t)) }).collect()
    }
    /// "The first two", "the last one", "the first of these". After "except" (`alone`) also "the last PR".
    fn place(&self, w: &[&str], i: usize, alone: bool) -> Option<(Vec<usize>, usize)> {
        let at = |i: usize| w.get(i).copied().unwrap_or_default();
        let (first, last) = (FIRST.contains(&at(i)), LAST.contains(&at(i)));
        if !first && !last { return None; }
        // "The last pull request", "the last api PR": the word for them may follow a little later.
        let thing = || (i + 1..i + 5).find(|&k| THING.contains(&at(k)) || !(PLAIN.contains(&at(k)) || !at(k).is_empty() && !STOP.contains(&at(k)) && !self.by(at(k)).is_empty())).map(at);
        let (k, used) = match count(at(i + 1)).filter(|_| at(i + 1) != "one") {
            Some(k) => (k, 2),
            None if at(i + 1) == "of" || alone && (at(i + 1).is_empty() || thing().is_some_and(|t| THING.contains(&t) && !t.ends_with('s') && t != "page")) => (1, 1),
            None => return None,
        };
        let n = self.len();
        (!OTHER.contains(&at(i + used))).then(|| (if first || self.falls { (0..k.min(n)).collect() } else { (n.saturating_sub(k)..n).collect() }, used))
    }
    /// The ones that a phrase names, by place, number or word. None where one of its words fits none of them.
    fn named(&self, w: &[&str]) -> Option<BTreeSet<usize>> {
        let (mut out, mut i) = (BTreeSet::new(), 0);
        while i < w.len() && !STOP.contains(&w[i]) && !deed(w[i]) {
            if let Some((which, used)) = self.place(w, i, true) { out.extend(which); i += used; continue; }
            let x = w[i];
            i += 1;
            if PLAIN.contains(&x) || x == "'s" { continue; }
            let hits = self.by(x);
            if hits.is_empty() && !THING.contains(&x) { return None; }
            if hits.len() < self.len() { out.extend(hits); }
        }
        Some(out).filter(|v| !v.is_empty() && v.len() < self.len())
    }
    /// What stands around the word for them: "the api PRs", "the PRs about the login", "the PRs in the docs
    /// repo". All where nothing there tells them apart, and None where only reading tells.
    fn around(&self, w: &[&str]) -> Option<BTreeSet<usize>> {
        const SENT: &[&str] = &["sent", "send", "shared", "share", "posted", "mentioned", "gave", "dropped", "listed", "linked", "pasted", "put", "wrote", "asked", "wants", "wanted", "needs", "said", "added", "bheje", "bheja", "bheji", "diye", "dale", "daale", "likhe", "message", "chat", "thread", "channel", "mail", "email", "here", "there", "above", "below"];
        let at = |i: usize| w.get(i).copied().unwrap_or_default();
        let mut out: Option<BTreeSet<usize>> = None;
        for i in (0..w.len()).filter(|&i| THING.contains(&w[i])) {
            let mut own = BTreeSet::new();
            for &x in w[..i].iter().rev() {
                if BEGIN.contains(&x) || deed(x) || READS.contains(&x) || STOP.contains(&x) { break; }
                if PLAIN.contains(&x) || count(x).is_some() { continue; }
                let hits = self.by(x);
                if hits.is_empty() && !THING.contains(&x) { return None; }
                if hits.len() < self.len() { own.extend(hits); }
            }
            match at(i + 1) {
                "about" | "touching" | "with" | "without" | "where" | "named" | "called" | "labeled" | "labelled" | "tagged" | "related" | "concerning" => own.extend(self.named(&w[i + 2..])?),
                "for" if !matches!(at(i + 2), "me" | "us" | "them" | "him" | "her" | "'s" | "review" | "approval" | "today") => own.extend(self.named(&w[i + 2..])?),
                // "That Ana sent" says where they are, and "that touch the docs" which ones.
                "that" | "which" | "who" | "whose" | "jo" => if !w[i + 2..].iter().take(8).any(|x| SENT.contains(x)) { return None; },
                "from" | "in" | "on" | "of" | "at" | "under" => for (j, x) in w.iter().enumerate().skip(i + 2).take_while(|(_, x)| !STOP.contains(x) && !deed(x)) {
                    let hits = self.by(x);
                    if hits.is_empty() || hits.len() == self.len() || PLAIN.contains(x) { continue; }
                    // "From the web chat" is a place as well.
                    if !matches!(at(j + 1), "repo" | "repos" | "repository" | "project" | "service" | "side" | "module" | "package") { return None; }
                    own.extend(hits);
                },
                _ => {}
            }
            if !own.is_empty() { out.get_or_insert_default().extend(own); }
        }
        Some(out.unwrap_or_else(|| (0..self.len()).collect()))
    }
}

/// Which of these a request means, each given by its name and address, in their order. `start`: the one
/// that is opened first. None where that cannot be told from the words alone.
pub fn meant(request: &str, all: &[(String, String)], start: usize) -> Option<Vec<usize>> { tell(request, all, start, false) }
/// The same for a request that means one of them: "the last PR in Ana's message", "PR 14", "the docs one".
/// None where its words fit more than one.
pub fn one(request: &str, all: &[(String, String)]) -> Option<usize> { tell(request, all, 0, true).filter(|m| m.len() == 1).map(|m| m[0]) }
fn tell(request: &str, all: &[(String, String)], start: usize, alone: bool) -> Option<Vec<usize>> {
    let (said, mut things) = (plainly(request), Things::new(all));
    let w: Vec<&str> = said.iter().map(String::as_str).collect();
    // In a message the last ones are those that stand last, whatever their numbers.
    things.falls &= !w.iter().any(|x| matches!(*x, "message" | "messages" | "mail" | "email" | "chat" | "thread" | "comment" | "channel" | "these" | "those" | "them" | "bottom"));
    let find = |k: &[&str]| (0..w.len()).find(|&i| w[i..].starts_with(k));
    let except = EXCEPT.iter().find_map(|k| find(k).map(|i| (i, i + k.len())));
    let only = if except.is_some() { None } else { ["only", "sirf"].iter().find_map(|k| find(&[*k])).map(|i| (i, i + 1)) };
    // "9 number chhodkar": that stands behind it.
    let behind = ["chhodkar", "chhod"].iter().find_map(|k| find(&[*k]));
    let head = &w[..except.or(only).map_or(w.len(), |c| c.0)];
    let mut out: Vec<usize> = things.around(if behind.is_some() { &[] } else { head })?.into_iter().collect();
    let named = numbers(head, true);
    let ids: Vec<usize> = out.iter().copied().filter(|&k| things.ids[k].iter().any(|m| named.contains(m))).collect();
    let every = head.iter().any(|x| matches!(*x, "all" | "every" | "each" | "everything" | "sab" | "saare" | "sare" | "sabhi"));
    let some = (0..head.len()).find_map(|i| count(head[i]).filter(|_| head[i] != "one" && !OTHER.contains(head.get(i + 1).unwrap_or(&"")) && head[i + 1..].iter().take(3).any(|x| THING.contains(x) || *x == "of")))
        .or_else(|| head.iter().any(|x| matches!(*x, "both" | "dono")).then_some(2));
    if let Some(end) = behind {
        out.retain(|&k| !things.ids[k].iter().any(|m| w[end.saturating_sub(4)..end].contains(&m.as_str())));
        if out.len() == things.len() { return None; }
    } else if let Some((which, _)) = (0..head.len()).find_map(|i| things.place(head, i, alone)) {
        // Of those that are left, not of all that stand there.
        let (k, last) = (which.len(), which.first() != Some(&0));
        out = if last { out.split_off(out.len().saturating_sub(k)) } else { out.into_iter().take(k).collect() };
    } else if !ids.is_empty() && !every {
        out = ids;
    } else if let Some(k) = some.filter(|k| *k < out.len()) {
        // So many, from the one on that it begins with.
        let from = out.iter().position(|i| *i == start).unwrap_or(0).min(out.len() - k);
        out = out[from..from + k].to_vec();
    } else if head.iter().any(|x| matches!(*x, "other" | "others" | "rest" | "remaining" | "next" | "baaki" | "baki")) {
        return None;
    }
    if let Some((_, from)) = except { let not = things.named(&w[from..])?; out.retain(|k| !not.contains(k)); }
    if let Some((_, from)) = only { let just = things.named(&w[from..])?; out.retain(|k| just.contains(k)); }
    Some(out).filter(|o| !o.is_empty())
}

#[test]
fn which_of_them_are_meant() {
    let all: Vec<(String, String)> = [("", "api", 12), ("", "web", 9), ("Fix the login", "web", 31), ("", "api", 14), ("", "docs", 7)].iter().map(|(name, repo, n)| (name.to_string(), format!("https://github.com/acme/{repo}/pull/{n}"))).collect();
    let every = || Some(vec![0, 1, 2, 3, 4]);
    for (request, which) in [
        ("approve all the PRs in Ana's last message", every()), ("approve these 5 PRs", every()), ("open the PRs from Ana's latest 2 messages", every()), ("saare PRs approve kar do", every()), ("open all the PRs from Ana's latest message and approve them", every()),
        ("approve the github PRs that Ana sent in this chat", every()), ("there are some PR links in Ana's message, can you approve all of them", every()), ("Approve these PRs from Ana", every()), ("saare PRs approve kar do jo Ana ne bheje hai", every()), ("approve all the pull requests in the last message", every()),
        ("open those github links and approve each one", every()), ("please approve the PR links here", every()), ("approve Ana's PRs", every()), ("go through the PRs from Ana and approve them", every()), ("can you open slack and approve all the PRs Ana sent", every()), ("merge the PRs in Ana's message", every()),
        ("check the PRs Ana sent and if they look fine approve them", every()), ("review the PRs from Ana's message and approve the ones that are safe", None), ("approve the open PRs for me", every()), ("approve the new PRs from the web chat", None),
        ("approve all the PRs from Ana except number 9", Some(vec![0, 2, 3, 4])), ("approve all PRs but not 9 and 14", Some(vec![0, 2, 4])), ("approve all but the docs one and merge them", Some(vec![0, 1, 2, 3])), ("approve them all except the last one", Some(vec![0, 1, 2, 3])), ("approve all of them, skip the web ones", Some(vec![0, 3, 4])), ("9 number chhodkar sab approve kar do", Some(vec![0, 2, 3, 4])),
        ("approve the api PRs except 14", Some(vec![0])), ("approve all PRs except the docs PRs", Some(vec![0, 1, 2, 3])),
        ("approve only the api PRs from Ana's message", Some(vec![0, 3])), ("approve only 12 and 7", Some(vec![0, 4])), ("approve only the one about the login", Some(vec![2])), ("sirf docs wale approve karo", Some(vec![4])),
        ("approve the api PRs from Ana's message", Some(vec![0, 3])), ("approve the api and docs PRs", Some(vec![0, 3, 4])), ("api wale PRs approve kar do", Some(vec![0, 3])), ("approve the PRs in the web repo", Some(vec![1, 2])), ("approve the PRs about the login", Some(vec![2])), ("approve the PRs for the api", Some(vec![0, 3])),
        ("approve the first two PRs in Ana's message", Some(vec![0, 1])), ("open the last 3 links", Some(vec![2, 3, 4])), ("approve PRs 9 and 14", Some(vec![1, 3])), ("approve the first of these PRs", Some(vec![0])), ("approve the first two web PRs", Some(vec![1, 2])),
        ("approve 2 PRs from Ana", Some(vec![0, 1])), ("approve both PRs", Some(vec![0, 1])), ("approve Ana's 3 PRs", Some(vec![0, 1, 2])),
        // Nobody can tell from this which ones.
        ("approve only those PRs that touch the docs", None), ("approve all except the risky ones", None), ("approve only the ones from Ben", None), ("approve all except the big api ones", None), ("approve the small PRs from Ana", None), ("approve the PRs that are safe", None), ("approve the PRs with green checks", None), ("approve the other PRs", None), ("approve the rest of the PRs", None),
    ] { assert_eq!(meant(request, &all, 0), which, "{request}"); }
    // One of them, by its place, its number or a word of its name.
    for (request, which) in [("approve the last PR in Ana's message", Some(4)), ("approve the first PR from Ana's message", Some(0)), ("approve the last pull request in that message", Some(4)), ("approve the last api PR in the chat", Some(3)), ("merge the last of these", Some(4)), ("open PR 14", Some(3)), ("approve PR number 9 from Ana", Some(1)), ("approve #31", Some(2)), ("approve the docs PR that Ana sent", Some(4)),
        ("approve the PR that Ana sent", None), ("approve the api PR", None), ("approve the risky PR", None), ("approve the PR in the last message", None), ("go to the last page and approve the PR there", None)] { assert_eq!(one(request, &all), which, "{request}"); }
    // In a list with the newest at the top, those that came last stand first.
    let list: Vec<(String, String)> = [44, 43, 40, 12].iter().map(|n| (format!("Change {n}"), format!("https://github.com/acme/api/pull/{n}"))).collect();
    assert_eq!((meant("approve the last two PRs", &list, 0), one("approve the last PR I opened", &list), one("approve the last PR in this message", &list)), (Some(vec![0, 1]), Some(0), Some(3)));
    // As many as were said, from where it began.
    assert_eq!((meant("approve these 2 PRs", &all, 2), meant("approve these 2 PRs", &all, 4)), (Some(vec![2, 3]), Some(vec![3, 4])));
}
#[test]
fn numbers_that_name_things() {
    for (request, want) in [("approve PRs 9 and 14 from Ana's message", vec!["9", "14"]), ("approve PR 9, 14 and 31", vec!["9", "14", "31"]), ("approve #14 and #9", vec!["14", "9"]), ("close ENG-14 and ENG-20", vec!["eng-14", "eng-20"]), ("close ticket eng 14", vec!["14"]), ("approve PR nine", vec!["9"]), ("PR number 14 approve kar do", vec!["14"]), ("14 number PR approve karo", vec!["14"]), ("approve PR 7 and 14", vec!["7", "14"]), ("approve PR 14 and 2 others", vec!["14"]), ("what does PR 14 change", vec!["14"]),
        ("approve 2 PRs from Ana", vec![]), ("approve these 5 PRs", vec![]), ("approve the last 3 PRs", vec![]), ("set a timer for 14 minutes", vec![]), ("buy 2 pens", vec![]), ("issues from the last 3 days", vec![]), ("request 1 day off", vec![]), ("message #general that lunch is at 1", vec![]), ("add 5 and 7", vec![]), ("approve the PRs", vec![])] {
        assert_eq!(ids(request), want, "{request}");
    }
    let fits = |to: &str, id: &str| has(to, id);
    assert!(fits("https://github.com/acme/api/pull/14/files#diff-9", "14") && !fits("https://github.com/acme/api/pull/14/files#diff-9", "9") && fits("https://linear.app/acme/issue/ENG-14/fix-login", "eng-14") && fits("https://acme.atlassian.net/browse/SUP-4512", "4512") && fits("https://x.example/ticket?id=77", "77"));
    assert!(!fits("https://github.com/acme/api2/pull/3", "2") && !fits("https://14.example/pull/3", "14"));
    for (request, all) in [("approve PR 14", true), ("please approve PRs 9 and 14", true), ("merge ENG-14", true), ("approve PR 14 from Ana's message", false), ("approve PR 14 if the checks pass", false), ("approve PR 14 and tell Ben", false)] { assert_eq!(bare(request), all, "{request}"); }
}
