//! Sums over a table that was read. A small model takes the largest single row for the largest total, so
//! code adds up what belongs together and says it with the table.

/// The cells of one line. A comma in quotes divides nothing.
fn cells(line: &str, by: char) -> Vec<String> {
    let (mut out, mut quoted) = (vec![String::new()], false);
    for c in line.trim_end_matches('\r').chars() {
        if c == '"' { quoted = !quoted; } else if c == by && !quoted { out.push(String::new()); } else { out.last_mut().unwrap().push(c); }
    }
    out.iter().map(|c| c.trim().to_string()).collect()
}
fn number(cell: &str) -> Option<f64> {
    let t: String = cell.trim_matches(|c: char| "₹$€£% ".contains(c)).chars().filter(|c| *c != ',').collect();
    t.parse().ok().filter(|n: &f64| n.is_finite())
}
fn plain(n: f64) -> String { let s = format!("{n:.2}"); s.trim_end_matches('0').trim_end_matches('.').to_string() }

/// Does the question compare or add up?
fn asks(request: &str) -> bool {
    let r = request.to_lowercase();
    r.split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "total" | "totals" | "sum" | "sums" | "add" | "most" | "least" | "highest" | "lowest" | "biggest" | "smallest" | "largest" | "best" | "worst" | "top" | "overall" | "altogether" | "average" | "spent" | "spend" | "earned" | "much" | "per" | "by"))
}

/// A count that only ever goes up from one day to the next, such as a meter: what lies between two rows is what
/// was used, and a sum over it says nothing.
fn steps(head: &[String], rows: &[Vec<String>], s: usize) -> Option<String> {
    let day = |t: &str| t.len() > 5 && t.chars().filter(|c| c.is_ascii_digit()).count() > 3 && t.chars().all(|c| c.is_ascii_digit() || "-./: T".contains(c));
    let g = (0..head.len()).find(|g| *g != s && rows.iter().all(|r| day(&r[*g])))?;
    let all: Vec<f64> = rows.iter().map(|r| number(&r[s])).collect::<Option<_>>()?;
    // Small numbers may go up by chance; a count that runs is large beside its steps.
    let most = all.windows(2).map(|w| w[1] - w[0]).fold(0., f64::max);
    if all.windows(2).any(|w| w[1] < w[0]) || most <= 0. || most * 3. > all[0] { return None; }
    let mut each: Vec<(usize, f64)> = all.windows(2).map(|w| w[1] - w[0]).enumerate().collect();
    if each.len() > 24 { each.sort_by(|a, b| b.1.total_cmp(&a.1)); each.truncate(8); }
    let top = each.iter().fold(each[0], |a, b| if b.1 > a.1 { *b } else { a });
    let say = |(i, n): (usize, f64)| format!("from {} to {}: {}", rows[i][g], rows[i + 1][g], plain(n));
    Some(format!("{} only goes up, so it is a running count, and what came in between is the difference to the next row: {}; the most {}; in all {}", head[s], each.iter().map(|e| say(*e)).collect::<Vec<_>>().join(", "), say(top), plain(all[all.len() - 1] - all[0])))
}

/// The sums of a table, for each group that stands in more than one row, and over all.
pub fn told(request: &str, text: &str) -> Option<String> {
    if !asks(request) { return None; }
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let by = [',', '\t', ';'].into_iter().find(|by| lines.first().is_some_and(|l| l.contains(*by)))?;
    let head = cells(lines[0], by);
    let rows: Vec<Vec<String>> = lines[1..].iter().map(|l| cells(l, by)).collect();
    // Anything that is no table all through is left to the reader.
    if rows.len() < 3 || head.len() < 2 || head.iter().any(|h| h.is_empty() || number(h).is_some()) || rows.iter().any(|r| r.len() != head.len()) { return None; }
    let id = |h: &str| { let h = h.to_lowercase(); matches!(h.as_str(), "id" | "no" | "nr" | "year" | "zip" | "phone" | "code" | "#") || h.ends_with(" id") || h.ends_with("_id") };
    let sums: Vec<usize> = (0..head.len()).filter(|c| !id(&head[*c]) && rows.iter().all(|r| r[*c].is_empty() || number(&r[*c]).is_some()) && rows.iter().any(|r| !r[*c].is_empty())).take(3).collect();
    let mut out = vec![];
    for s in sums {
        let of = |r: &Vec<String>| number(&r[s]).unwrap_or(0.);
        if let Some(said) = steps(&head, &rows, s) { out.push(said); continue; }
        out.push(format!("{} over all {} rows: {}", head[s], rows.len(), plain(rows.iter().map(of).sum())));
        for g in (0..head.len()).filter(|g| *g != s && !rows.iter().all(|r| number(&r[*g]).is_some())).take(3) {
            let mut all: Vec<(&str, f64, usize)> = vec![];
            for r in &rows { match all.iter_mut().find(|a| a.0.eq_ignore_ascii_case(&r[g])) { Some(a) => { a.1 += of(r); a.2 += 1; } None => all.push((&r[g], of(r), 1)) } }
            // Each stands there once: its row says it all.
            if all.len() < 2 || all.len() == rows.len() || all.len() > 60 { continue; }
            all.sort_by(|a, b| b.1.total_cmp(&a.1));
            let say = |a: &(&str, f64, usize)| format!("{} {}", a.0, plain(a.1));
            let some: Vec<String> = if all.len() > 7 { all[..5].iter().map(say).chain(["…".into()]).chain(all.last().map(say)).collect() } else { all.iter().map(say).collect() };
            out.push(format!("{} by {}, added up: {}", head[s], head[g], some.join(", ")));
        }
    }
    (!out.is_empty()).then(|| format!("(Counted by code from this table: {}. Use these sums; one row may be only a part of a total.)", out.join("; ")))
}

#[test]
fn a_running_count_is_told_by_its_steps() {
    let t = "day,km\n2026-03-01,48210\n2026-04-01,48950\n2026-05-01,49105\n2026-06-01,50012\n";
    let s = told("in which month did i drive the most?", t).unwrap();
    assert!(s.contains("from 2026-03-01 to 2026-04-01: 740") && s.contains("the most from 2026-05-01 to 2026-06-01: 907") && s.contains("in all 1802") && !s.contains("over all"), "{s}");
    // Sales that happen to rise are still added up.
    assert!(told("the total?", "day,sales\n2026-03-01,10\n2026-04-01,20\n2026-05-01,35\n").unwrap().contains("over all 3 rows: 65"));
}

#[test]
fn rows_that_belong_together_are_added_up() {
    let t = "month,region,sales\nmarch,north,905\nmarch,south,120\naugust,north,540\naugust,south,560\ndecember,south,930\n";
    let s = told("which month had the highest total sales?", t).unwrap();
    assert!(s.contains("over all 5 rows: 3055") && s.contains("sales by month, added up: august 1100, march 1025, december 930") && s.contains("sales by region, added up: south 1610, north 1445"), "{s}");
    let q = "name;amount\nAna;\"1,200.50\"\nBen;₹300\nAna;99.5\n";
    assert!(told("how much did Ana spend?", q).unwrap().contains("amount by name, added up: Ana 1300, Ben 300"));
    // No table, nothing to add, or nobody asked.
    for (r, t) in [("open it", t), ("the highest?", "a,b\n1"), ("the highest?", "Dear Ana, hello\nhow are you\nfine, thanks\nbye"), ("the total?", "a,b\nx,1\ny,2,3\nz,4\n"), ("the total?", "")] { assert!(told(r, t).is_none(), "{r} {t}"); }
}
