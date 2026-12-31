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
fn rows_that_belong_together_are_added_up() {
    let t = "month,region,sales\nmarch,north,905\nmarch,south,120\naugust,north,540\naugust,south,560\ndecember,south,930\n";
    let s = told("which month had the highest total sales?", t).unwrap();
    assert!(s.contains("over all 5 rows: 3055") && s.contains("sales by month, added up: august 1100, march 1025, december 930") && s.contains("sales by region, added up: south 1610, north 1445"), "{s}");
    let q = "name;amount\nAna;\"1,200.50\"\nBen;₹300\nAna;99.5\n";
    assert!(told("how much did Ana spend?", q).unwrap().contains("amount by name, added up: Ana 1300, Ben 300"));
    // No table, nothing to add, or nobody asked.
    for (r, t) in [("open it", t), ("the highest?", "a,b\n1"), ("the highest?", "Dear Ana, hello\nhow are you\nfine, thanks\nbye"), ("the total?", "a,b\nx,1\ny,2,3\nz,4\n"), ("the total?", "")] { assert!(told(r, t).is_none(), "{r} {t}"); }
}
