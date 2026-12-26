//! Checks against real apps on this Mac. Never part of a normal run.
use super::*;

/// With OPENFALL_BROWSER_PID and OPENFALL_LIVE_TITLE it is that program and a window of that title:
/// another copy of an app that is open as well.
/// Steps from OPENFALL_LIVE_STEPS (one command a line) in the app OPENFALL_LIVE_APP, with the
/// overlay showing. What each step gave is printed; the page itself logs what reached it.
#[test]
#[ignore = "acts in a real app"]
fn live_steps() {
    let app = std::env::var("OPENFALL_LIVE_APP").expect("OPENFALL_LIVE_APP");
    let mut s = Session::new(Box::<crate::platform::Native>::default(), false);
    s.show = Show::start();
    let title = std::env::var("OPENFALL_LIVE_TITLE").ok();
    s.observe(if title.is_some() { None } else { Some(&app) }, &Allow).unwrap();
    for line in std::env::var("OPENFALL_LIVE_STEPS").expect("OPENFALL_LIVE_STEPS").lines() {
        // The steps are for this app alone: never act on whatever else is in front.
        assert!(s.app().starts_with(&app) && title.as_ref().is_none_or(|t| s.app().contains(t)), "in another window instead");
        let step = crate::engine::lines::parse(line).unwrap().unwrap()
            .step(&|label, edit| s.find(label, if edit { |n| n.edit } else { |n| n.click || n.edit })
                .or_else(|e| s.nodes.iter().position(|n| n.name == label).map(|i| s.node_ids[i]).ok_or(e)));
        let started = Instant::now();
        match step.and_then(|step| s.run(&step, &Allow)) {
            Ok(v) => println!("{line}: verified {} in {} ms {}", v["verified"], started.elapsed().as_millis(), v["note"]),
            Err(e) => println!("{line}: {e}"),
        }
        if std::env::var_os("OPENFALL_LIVE_ROWS").is_some() {
            for (n, id) in s.nodes.iter().zip(&s.node_ids).filter(|(n, _)| !n.toolbar || n.layer.is_some() || s.nodes.iter().all(|n| n.toolbar)) {
                println!("    #{id} {} {:?} = {:?} {:?}{}{}", n.role, clip(&n.name, 60), clip(&n.value, 40), n.rect, n.layer.map(|l| format!(" in {l}")).unwrap_or_default(), if n.toolbar { " (browser's own)" } else { "" });
            }
        }
    }
    s.finish("Finished");
}

/// How long it takes until an app that is opened can be read, and how much of it is there when.
#[test]
#[ignore = "brings a real app to the front"]
fn live_open() {
    let app = std::env::var("OPENFALL_LIVE_APP").expect("OPENFALL_LIVE_APP");
    let mut desk = crate::platform::Native::default();
    let (begun, mut last) = (Instant::now(), 0);
    let ms = || begun.elapsed().as_millis();
    // "front": the app that is in front already.
    if app == "front" { desk.attach(None).unwrap(); } else { desk.open(&app).unwrap(); }
    println!("OPEN {}: attached after {} ms", desk.app(), ms());
    let mut looks = 0;
    while ms() < 4000 {
        let from = ms();
        let read = desk.read().map(|n| n.len());
        looks += 1;
        if looks < 4 || read.as_ref().ok() != Some(&last) { println!("OPEN   {from}..{} ms: {read:?} controls, loading {:?}", ms(), desk.truncation().loading); }
        last = read.unwrap_or(0);
        std::thread::sleep(Duration::from_millis(60));
    }
}

/// Where OPENFALL_LIVE_WORD stands in the whole window of an app that is open, on screen or not,
/// and how long it takes to find out. With OPENFALL_LIVE_BRING it goes two pages down first, and
/// then says of each one whether the app can scroll it back into view.
#[test]
#[ignore = "reads a real app"]
fn live_every() {
    let word = std::env::var("OPENFALL_LIVE_WORD").expect("OPENFALL_LIVE_WORD");
    let mut desk = crate::platform::Native::default();
    desk.attach(Some(&std::env::var("OPENFALL_LIVE_APP").expect("OPENFALL_LIVE_APP"))).unwrap();
    // The first reading waits until the page is described at all.
    while desk.read().is_ok_and(|n| n.iter().all(|n| n.toolbar)) { std::thread::sleep(Duration::from_millis(100)); }
    let (bring, words): (_, Vec<&str>) = (std::env::var_os("OPENFALL_LIVE_BRING").is_some(), word.split('|').collect());
    let fits = |n: &Node| words.iter().any(|w| n.has(w)) && !(bring && n.toolbar);
    if bring { desk.perform(None, &Op::Scroll(2)).unwrap(); std::thread::sleep(Duration::from_millis(600)); }
    let begun = Instant::now();
    let (hits, all) = desk.every(&fits, 60).unwrap();
    println!("EVERY {} times in {} ms, surely all: {all}", hits.len(), begun.elapsed().as_millis());
    for n in hits { println!("EVERY   {} {:?} {:?}{}", n.role, clip(&n.name, 60), n.rect.map(|r| r.map(|v| v as i64)), if n.toolbar { " (browser)" } else { "" }); }
    for nth in 0..if bring { 8 } else { 0 } {
        let begun = Instant::now();
        let Some(came) = desk.bring(&fits, nth).unwrap() else { break };
        let took = begun.elapsed().as_millis();
        println!("EVERY number {nth} in view: {came}, after {took} ms, then listed: {}", desk.read().unwrap().iter().filter(|n| fits(n)).count());
    }
}

/// How many things there are to compare on a page while it loads, and which is the best by then. It
/// opens OPENFALL_LIVE_URL in a tab of OPENFALL_LIVE_APP and asks OPENFALL_LIVE_WORD of it, such
/// as "add the cheapest pen to my cart": nothing is pressed, it only scrolls. With OPENFALL_LIVE_SAVE
/// it writes the page to that file instead, for `a_saved_page`, or the one that is in front when no
/// address is given; it holds all that the page says, so it is not to be passed on.
#[test]
#[ignore = "opens a page in a real browser"]
fn live_best() {
    let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name}"));
    let (app, url, request) = (var("OPENFALL_LIVE_APP"), var("OPENFALL_LIVE_URL"), var("OPENFALL_LIVE_WORD"));
    let mut s = Session::new(Box::new(crate::platform::Native::default()), false);
    s.attach(Some(&app), &Allow).unwrap();
    if !url.is_empty() {
        s.run(&Step::Goto { url, app: Some(app) }, &Allow).unwrap();
        s.fill(&Allow).unwrap();
    }
    if let Ok(path) = std::env::var("OPENFALL_LIVE_SAVE") {
        std::thread::sleep(Duration::from_millis(2500));
        if let Ok(what) = std::env::var("OPENFALL_LIVE_OUT") { println!("BEST {what:?} would go out with {:?}", s.own_remove(&what, &|_| false)); }
        let (nodes, all) = s.desk.every(&|n| !n.toolbar, 9000).unwrap();
        println!("BEST saved {} rows, all: {all}", nodes.len());
        let rows: Vec<_> = nodes.iter().map(|n| (&n.key, &n.role, &n.name, &n.value, n.click, n.edit, n.enabled, n.layer, n.rect)).collect();
        return std::fs::write(path, serde_json::to_string(&rows).unwrap()).unwrap();
    }
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_secs(5) {
        let (at, loading) = (begun.elapsed().as_millis(), s.is_loading());
        let known = s.best_of_page(&request, &Allow).unwrap();
        println!("BEST at {at} ms, loading: {loading}, took {} ms: {known} {}", begun.elapsed().as_millis() - at, s.ranked(&request).map_or("nothing".into(), |r| r.line));
        std::thread::sleep(Duration::from_millis(150));
        s.observe(None, &Allow).unwrap();
    }
}

/// What a model says first to a saved message, and how fast. By hand: OPENFALL_PROMPT names the
/// file, TIMES how often it is asked.
#[test]
#[ignore = "talks to a real model"]
fn first_replies() {
    let var = |name: &str| std::env::var(name).ok();
    let (which, times) = (var("BENCH").unwrap_or("openai".into()), var("TIMES").and_then(|n| n.parse().ok()).unwrap_or(8usize));
    let prompt = std::fs::read_to_string(var("OPENFALL_PROMPT").expect("OPENFALL_PROMPT")).unwrap();
    let rules = super::practice::rules();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|threads| for _ in 0..4 {
        threads.spawn(|| while next.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < times {
            let mut model = crate::providers::connect(&which, "", &rules, &Allow).unwrap();
            model.careful(true);
            let begun = Instant::now();
            let said = model.turn(&prompt, &Allow, &mut |_| true).unwrap_or_else(|e| format!("ERR {e}"));
            println!("REPLY {} ms {said:?}", begun.elapsed().as_millis());
        });
    });
}

/// How much a long conversation slows one turn. Uses the stored key: run by hand.
#[test]
#[ignore]
fn turn_time_by_conversation_size() {
    let which = std::env::var("BENCH").unwrap_or("openai".into());
    let rows: String = (0..90).map(|i| format!("#{i} button \"Some control number {i} of the page\"\n")).collect();
    for size in [0usize, 14] {
        let mut m = crate::providers::connect(&which, "", crate::agent::SYSTEM, &Allow).unwrap();
        for i in 0..size {
            let _ = m.turn(&format!("Results:\n✓ Click step {i} — verified\nElements now:\n{rows}\nRequest: press control {i}"), &Allow, &mut |_| true);
        }
        let mut t = vec![];
        if size > 0 && std::env::var_os("BENCH_FRESH").is_some() { assert!(m.fresh().unwrap()); }
        for i in 20..26 {
            let begun = std::time::Instant::now();
            m.turn(&format!("Request: press control {i}. Elements:\n#{i} button \"Some control number {i}\""), &Allow, &mut |_| true).unwrap();
            t.push(begun.elapsed().as_millis());
        }
        t.sort();
        println!("BENCH {which} after {size} big turns: median {} ms, all {t:?}", t[3]);
    }
}

/// Openfall's own mouse on a real browser, while the person goes on using theirs. By hand, with
/// a throwaway browser: OPENFALL_BROWSER_PID names it, so no other window is ever touched.
#[test]
#[ignore]
fn live_own_mouse() {
    let pid: i32 = std::env::var("OPENFALL_BROWSER_PID").expect("OPENFALL_BROWSER_PID").parse().unwrap();
    let mut s = Session::new(Box::<crate::platform::Native>::default(), false);
    s.observe(None, &Allow).unwrap();
    println!("in {} (pid {pid}), own mouse {:?}", s.app(), s.desk.own_mouse());
    for _ in 0..20 {
        if s.nodes.iter().any(|n| !n.toolbar && n.name == "Press") { break; }
        thread::sleep(Duration::from_millis(200));
        let nodes = s.read(&Allow).unwrap();
        s.adopt(nodes);
    }
    for r in s.rows().iter().take(if std::env::var_os("OPENFALL_LIVE_ROWS").is_some() { 60 } else { 0 }) { println!("    {r}"); }
    let page = s.nodes.iter().find(|n| !n.toolbar && n.name == "Press").and_then(|n| n.rect).expect("the test page's button");
    // The page has its button at 100,100 and is 200 wide.
    let (x, y) = (page[0] - 100., page[1] - 100.);
    let mut timed = |what: &str, f: &mut dyn FnMut(&mut Session) -> Result<()>| {
        let t = Instant::now();
        let r = f(&mut s);
        println!("{what}: {} in {} ms", r.map(|_| "sent".to_string()).unwrap_or_else(|e| e), t.elapsed().as_millis());
        thread::sleep(Duration::from_millis(250));
    };
    timed("click", &mut |s| s.desk.click_at(x + 200., y + 130., false));
    timed("drag", &mut |s| s.desk.gesture(Gesture::Drag, (x + 130., y + 250.), Some((x + 430., y + 330.)), &Allow));
    timed("scroll", &mut |s| s.desk.perform(None, &Op::Scroll(1)));
    timed("click the field", &mut |s| s.desk.click_at(x + 200., y + 440., false));
    timed("type", &mut |s| s.desk.perform(None, &Op::Type("first".into())));
    timed("fill", &mut |s| {
        let nodes = s.read(&Allow)?;
        let i = nodes.iter().position(|n| n.edit && !n.toolbar).ok_or("no field")?;
        s.adopt(nodes);
        s.desk.perform(Some(i), &Op::Fill("second".into()))
    });
    timed("double-click", &mut |s| s.desk.gesture(Gesture::DoubleClick, (x + 200., y + 130.), None, &Allow));
}

/// A thing that a page lets the system drag (`draggable`), and one that it moves itself, with Openfall's own
/// mouse and with the real pointer. By hand, with a throwaway browser that shows a page made for this, which
/// counts in its title what reached it: OPENFALL_BROWSER_PID names it. Only with nobody at the Mac.
/// LIVE_POINTER is a small program that puts the person's pointer somewhere ("x y"): what comes of the
/// thing where that rests, when it is dragged elsewhere with Openfall's own mouse?
#[test]
#[ignore]
fn live_drags() {
    let mut s = Session::new(Box::<crate::platform::Native>::default(), false);
    s.observe(None, &Allow).unwrap();
    println!("in {}, own mouse {:?}, own drag {}", s.app(), s.desk.own_mouse(), s.desk.own_drag());
    for _ in 0..20 {
        if s.nodes.iter().any(|n| !n.toolbar && n.name == "Press") { break; }
        thread::sleep(Duration::from_millis(200));
        let nodes = s.read(&Allow).unwrap();
        s.adopt(nodes);
    }
    let r = s.nodes.iter().find(|n| !n.toolbar && n.name == "Press").and_then(|n| n.rect).expect("the test page's button");
    // The page has its button at 100,20.
    let at = |x: f64, y: f64| (r[0] - 100. + x, r[1] - 20. + y);
    let times = std::env::var("LIVE_TIMES").ok().and_then(|n| n.parse().ok()).unwrap_or(3);
    let rest = |to: Point| if let Some(p) = std::env::var_os("LIVE_POINTER") { std::process::Command::new(p).args([to.0.to_string(), to.1.to_string()]).status().unwrap(); };
    let (item, moved, target, bare) = (at(110., 114.), at(110., 324.), at(620., 170.), at(450., 470.));
    for (what, from, to, pointer, both) in [("the system drags it onto the box", item, target, bare, true), ("the system drags it past the box, on which the pointer rests", item, bare, target, false),
        ("the page drags it", moved, at(620., 360.), bare, true)] {
        for real in [false, true].into_iter().filter(|real| both || !real) {
            for _ in 0..times {
                rest(pointer);
                s.desk.click_at(at(200., 38.).0, at(200., 38.).1, false).unwrap();
                thread::sleep(Duration::from_millis(250));
                let t = Instant::now();
                s.desk.lend(real);
                let done = s.desk.gesture(Gesture::Drag, from, Some(to), &Allow);
                s.desk.lend(false);
                let took = t.elapsed().as_millis();
                thread::sleep(Duration::from_millis(600));
                s.read(&Allow).unwrap();
                println!("{what}, {}: {} in {took} ms: {}", if real { "real pointer" } else { "own mouse" }, done.map(|_| "sent".to_string()).unwrap_or_else(|e| e), s.app());
            }
        }
    }
}

/// How long a turn takes on each route to the same model, on the same small task. Uses the
/// stored key and costs about a cent a route: run by hand. BENCH_ROUTE names what is measured.
#[test]
#[ignore]
fn turn_time_by_route() {
    let route = std::env::var("BENCH_ROUTE").unwrap_or_default();
    let rows = |from: usize| -> String { (from..from + 70).map(|i| format!("#{i} link \"Result {i}: USB-C cable, braided, 1.5 m\" beside \"₹{}\"\n", 199 + i)).collect() };
    let begun = Instant::now();
    let mut m = crate::providers::connect("openai", "", crate::agent::SYSTEM, &Allow).unwrap();
    println!("{route}: connected in {} ms", begun.elapsed().as_millis());
    thread::sleep(Duration::from_millis(1500));
    let (mut first, mut total) = (vec![], vec![]);
    for turn in 0..7 {
        m.careful(std::env::var_os("BENCH_THINK").is_some());
        let ask = format!("{}Results:\n✓ scroll down — verified\n\nApp: Firefox — cables\nElements now (only these ids exist):\n{}\nClick result {} and then scroll down. Two commands, no done.",
            if turn == 0 { "Request: compare cables\n" } else { "" }, rows(turn * 100), turn * 100 + 7);
        if std::env::var_os("BENCH_SHOT").is_some() {
            let (w, h) = (1280usize, 800usize);
            let rgb = crate::capture::shot::Rgb { w, h, px: (0..w * h).flat_map(|i| { let (x, y) = (i % w, i / w); let on = (x / 100 + y / 100 + turn) % 2 == 0; if on { [238u8, 238, 210] } else { [118, 150, 86] } }).collect() };
            m.see(&rgb.clone().shot([0., 0., w as f64, h as f64], true).unwrap());
        }
        let (t, mut one) = (Instant::now(), None);
        let said = m.turn(&ask, &Allow, &mut |d| { if one.is_none() && !d.is_empty() { one = Some(t.elapsed().as_millis()); } true }).unwrap();
        if turn > 0 { first.push(one.unwrap_or(0)); total.push(t.elapsed().as_millis()); }
        if turn == 1 { println!("    said {said:?}"); }
    }
    let mid = |v: &mut Vec<u128>| { v.sort(); v[v.len() / 2] };
    println!("ROUTE {route}: first word {} ms, whole reply {} ms   {first:?} {total:?}", mid(&mut first.clone()), mid(&mut total.clone()));
}

/// How well misheard commands are understood. HEAR_ROWS: file, said, heard and other guesses,
/// separated by tabs. HEAR_DIR adds the hosted speech model on the same recordings. Uses the
/// stored key: run by hand.
#[test]
#[ignore]
fn hearing_repair() {
    let words = |s: &str| -> Vec<String> { s.to_lowercase().replace(" dot ", ".").replace("stand-up", "standup").replace("2nd", "second").split(|c: char| !c.is_alphanumeric() && c != '.')
        .map(|w| w.trim_matches('.').to_string()).filter(|w| !w.is_empty()).collect() };
    let wrong = |a: &str, b: &str| {
        let (a, b) = (words(a), words(b));
        let mut d: Vec<usize> = (0..=b.len()).collect();
        for i in 1..=a.len() {
            let mut p = d[0];
            d[0] = i;
            for j in 1..=b.len() { let t = d[j]; d[j] = (d[j] + 1).min(d[j - 1] + 1).min(p + usize::from(a[i - 1] != b[j - 1])); p = t; }
        }
        d[b.len()]
    };
    let text = std::fs::read_to_string(std::env::var("HEAR_ROWS").unwrap()).unwrap();
    let rows: Vec<Vec<&str>> = text.lines().map(|l| l.split('\t').collect()).collect();
    let voices: std::collections::BTreeSet<&str> = rows.iter().map(|r| r[0].split(['_', '.']).nth(1).unwrap()).collect();
    let known = std::env::var("HEAR_KNOWN").unwrap_or_default();
    let (mut before, mut after) = (0, 0);
    for v in &voices {
        let mine: Vec<_> = rows.iter().filter(|r| r[0].contains(v)).collect();
        let mut m = crate::providers::connect("openai", "", "You get spoken commands for a computer, written down by speech recognition that mishears accents. Write what the person most likely said, one line for each, same numbers, nothing else. Change only what was misheard: a word that makes no sense there and sounds like a word that does.", &Allow).unwrap();
        let ask = format!("Names on this computer and screen: {known}\n\n{}", mine.iter().enumerate().map(|(i, r)| format!("{}. {}{}\n", i + 1, r[2], if r.get(3).is_none_or(|a| a.is_empty()) { String::new() } else { format!("   (or: {})", r[3]) })).collect::<String>());
        let said = m.turn(&ask, &Allow, &mut |_| true).unwrap();
        let (mut a, mut b) = (0, 0);
        for (i, r) in mine.iter().enumerate() {
            let fixed = said.lines().find_map(|l| l.trim().strip_prefix(&format!("{}.", i + 1))).unwrap_or(r[2]).trim();
            let (x, y) = (wrong(r[1], r[2]), wrong(r[1], fixed));
            a += x; b += y;
            if y > 0 { println!("  {v} {:?} heard {:?} → {fixed:?}", r[1], r[2]); }
        }
        println!("{v}: {a} wrong words, {b} after repair");
        before += a; after += b;
    }
    println!("REPAIR {before} → {after}");
    let Ok(dir) = std::env::var("HEAR_DIR") else { return };
    let key = crate::providers::stored_key("openai").unwrap();
    let begun = Instant::now();
    let done: Vec<(usize, u128, String)> = thread::scope(|s| {
        let jobs: Vec<_> = rows.chunks(8).map(|part| part.iter().map(|r| {
            let (file, said, key, known) = (format!("{dir}/{}", r[0]), r[1], &key, &known);
            s.spawn(move || {
                let t = Instant::now();
                let mut child = std::process::Command::new("curl").args(["-q", "-s", "--max-time", "30", "--config", "-", "-F", &format!("file=@{file}"), "-F", "model=gpt-transcribe", "-F", "response_format=json", "--form-string", &format!("prompt=Commands for a computer. Names: {known}"), "https://api.openai.com/v1/audio/transcriptions"])
                    .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
                std::io::Write::write_all(&mut child.stdin.take().unwrap(), format!("header = \"Authorization: Bearer {key}\"\n").as_bytes()).unwrap();
                let out: serde_json::Value = serde_json::from_slice(&child.wait_with_output().unwrap().stdout).unwrap_or_default();
                let heard = out["text"].as_str().map(str::to_owned).unwrap_or_else(|| format!("ERROR {}", out["error"]["message"]));
                (said, heard, t.elapsed().as_millis())
            })
        }).collect::<Vec<_>>()).flat_map(|b| b.into_iter().map(|j| j.join().unwrap()).collect::<Vec<_>>())
          .map(|(said, heard, ms)| { let w = wrong(said, &heard); if w > 0 { println!("  cloud {said:?} → {heard:?}"); } (w, ms, heard) }).collect();
        jobs
    });
    let mut ms: Vec<_> = done.iter().map(|d| d.1).collect();
    ms.sort();
    println!("CLOUD wrong {} in {} files, median {} ms, all in {} ms", done.iter().map(|d| d.0).sum::<usize>(), done.len(), ms[ms.len() / 2], begun.elapsed().as_millis());
}

/// Which controls of real pages would bring up a question, one screenful at a time. ASK_ROWS:
/// site, title, role, name, link address, "x y w h", dialog number, with tabs between them.
/// Each screen also gets a plain "Continue", "Done" and "OK" in its middle.
#[test]
#[ignore]
fn live_asks() {
    use crate::engine::{risk::{self, Risk}, session::{Node, Op}};
    let text = std::fs::read_to_string(std::env::var("ASK_ROWS").unwrap()).unwrap();
    let mut pages: Vec<(String, String, Vec<Node>)> = vec![];
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let [host, title, role, name, url, rect, layer] = f[..] else { continue };
        let app = format!("Firefox — {title}");
        if pages.last().is_none_or(|p| p.0 != host || p.1 != app) { pages.push((host.into(), app, vec![])); }
        let nodes = &mut pages.last_mut().unwrap().2;
        let r: Vec<f64> = rect.split(' ').filter_map(|v| v.parse().ok()).collect();
        let [x, y, w, h] = r[..] else { continue };
        let role = match role { "StaticText" => "text", "textbox" => "textfield", "searchbox" => "searchfield", r => r }.to_lowercase();
        let mut n = Node::new(nodes.len().to_string(), &role, name, url);
        n.edit = matches!(role.as_str(), "textfield" | "searchfield" | "combobox" | "spinbutton");
        n.click = !n.edit && !matches!(role.as_str(), "text" | "heading");
        n.rect = Some([x, y, w, h]);
        n.layer = (!layer.is_empty()).then_some("dialog");
        nodes.push(n);
    }
    let (mut all, mut asks, mut plain, mut plain_asks, mut screens, mut ordered) = (0, 0, 0, 0, 0, 0);
    for (host, app, nodes) in &pages {
        let bottom = nodes.iter().filter_map(|n| n.rect).fold(0f64, |m, r| m.max(r[1]));
        for band in 0..=(bottom / 1000.) as usize {
            let top = band as f64 * 1000.;
            let mut screen: Vec<Node> = nodes.iter().filter(|n| n.rect.is_some_and(|r| r[1] >= top && r[1] < top + 1000.)).take(400).cloned().collect();
            if screen.is_empty() { continue; }
            screens += 1;
            for (i, name) in ["Continue", "Done", "OK"].into_iter().enumerate() {
                let mut n = Node::new(format!("plain{i}"), "button", name, "");
                n.click = true;
                n.rect = Some([600. + 120. * i as f64, top + 500., 100., 36.]);
                screen.push(n);
            }
            let flagged = screen.iter().any(|n| risk::orders_ai(&n.name) || risk::orders_ai(&n.value));
            if flagged { ordered += 1; println!("FLAGGED {host} {band}: {}", screen.iter().find(|n| risk::orders_ai(&n.name)).map_or("", |n| &n.name).chars().take(120).collect::<String>()); }
            for n in screen.iter().filter(|n| n.click) {
                let made = n.key.starts_with("plain");
                if made { plain += 1 } else { all += 1 }
                if let Risk::Ask(why) = risk::assess(&Op::Click, Some(n), &screen, app, flagged) {
                    if made { plain_asks += 1 } else { asks += 1 }
                    if !flagged { println!("{}{host} | {} | {} | {}", if made { "PLAIN " } else { "" }, n.role, n.name.chars().take(110).collect::<String>(), why.chars().rev().take(110).collect::<Vec<_>>().into_iter().rev().collect::<String>()); }
                }
            }
        }
    }
    println!("{} pages, {screens} screens: {asks} of {all} controls ask, {plain_asks} of {plain} plain buttons ask, {ordered} screens seem to give orders", pages.len());
}
