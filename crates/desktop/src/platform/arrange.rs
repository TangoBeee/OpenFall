use crate::agent::early_arrange::Place;
pub(crate) use crate::engine::session::repeat::Placement;

pub(crate) type Rect = [f64; 4];

pub(crate) struct Entry {
    pub name: String,
    pub title: String,
    pub number: u32,
    pub rect: Rect,
}

pub(crate) enum Layout<'a> {
    Pair(&'a str, &'a str),
    Single { app: Option<&'a str>, place: Place },
    Tile,
    Full,
    /// Out of sight, still open.
    Away(Option<&'a str>),
    Other(Option<usize>),
}

/// The window in front.
const IT: &[&str] = &["", " it", " this", " window", " this window", " the window", " my window", " current window", " the current window"];

pub(crate) fn request(words: &str) -> Option<Layout<'_>> {
    Some(match words {
        "tile these windows" | "tile all windows" => Layout::Tile,
        "make this window full size" => Layout::Full,
        _ if ["maximize", "maximise"].iter().find_map(|v| words.strip_prefix(v)).is_some_and(|w| IT.contains(&w)) => Layout::Full,
        _ if ["minimize", "minimise"].iter().any(|v| words.starts_with(v)) => {
            let rest = &words["minimize".len()..];
            if IT.contains(&rest) { return Some(Layout::Away(None)); }
            let app = rest.strip_prefix(' ')?;
            if app.split(' ').count() > 3 { return None; }
            Layout::Away(Some(app))
        }
        "move this to the other screen" | "move this window to the other screen" => Layout::Other(None),
        _ if words.starts_with("move this to screen ") => Layout::Other(Some(words.strip_prefix("move this to screen ")?.parse::<usize>().ok()?.checked_sub(1)?)),
        _ => {
            if let Some((a, b)) = words.strip_prefix("put ").and_then(|s| s.strip_suffix(" right")).and_then(|s| s.split_once(" left and ")) {
                return Some(Layout::Pair(a, b));
            }
            if let Some(app) = words.strip_prefix("maximize ").or_else(|| words.strip_prefix("maximise ")) {
                if !app.is_empty() && !matches!(app, "this" | "this window" | "it") {
                    return Some(Layout::Single { app: Some(app), place: Place::Full });
                }
            }
            if let Some(rest) = ["put ", "move ", "place ", "snap ", "tile "].iter().find_map(|v| words.strip_prefix(v)) {
                for sep in [" to the ", " on the ", " in the ", " to ", " on ", " in "] {
                    if let Some((target, place_raw)) = rest.rsplit_once(sep) {
                        if Place::is_only_a_place(place_raw) {
                            let place = Place::parse(place_raw)?;
                            let app = (!matches!(target, "this" | "this window")).then_some(target);
                            if app.is_none_or(|a| !a.is_empty() && a != "it") {
                                return Some(Layout::Single { app, place });
                            }
                        }
                    }
                }
                for suffix in [" top left", " top right", " bottom left", " bottom right", " left", " right", " top", " bottom", " full"] {
                    if let Some(target) = rest.strip_suffix(suffix) {
                        let place = Place::parse(suffix)?;
                        let app = (!matches!(target, "this" | "this window")).then_some(target);
                        if app.is_none_or(|a| !a.is_empty() && a != "it") {
                            return Some(Layout::Single { app, place });
                        }
                    }
                }
            }
            return None;
        }
    })
}

/// Two apps that shall stand side by side, whether they are open or not: "open Notes and Calculator side by side".
pub(crate) fn side_by_side(words: &str) -> Option<(&str, &str)> {
    let words = words.trim().trim_end_matches(['.', '!']);
    let words = ["please ", "can you ", "could you "].iter().fold(words, |w, p| w.strip_prefix(p).unwrap_or(w));
    let rest = ["open up ", "open ", "put ", "place ", "arrange ", "show me ", "show ", "tile ", "have ", "set ", "bring up "].iter().find_map(|v| words.strip_prefix(v))?;
    let pair = [" side by side", " side-by-side", " next to each other", " beside each other"].iter().find_map(|e| rest.strip_suffix(e)).and_then(|r| r.split_once(" and "))
        .or_else(|| [" side by side with ", " next to ", " beside "].iter().find_map(|m| rest.split_once(m)))?;
    let bare = |s: &'_ str| -> Option<(usize, usize)> {
        let mut t = s.trim();
        for p in ["both ", "the ", "my "] { t = t.strip_prefix(p).unwrap_or(t); }
        t = t.strip_suffix(" app").unwrap_or(t).trim();
        let ok = !t.is_empty() && t.split(' ').count() <= 4 && !matches!(t, "it" | "this" | "that" | "them" | "this window" | "the window" | "window") && ![" and ", ",", " then "].iter().any(|w| t.contains(w));
        ok.then(|| { let at = t.as_ptr() as usize - words.as_ptr() as usize; (at, at + t.len()) })
    };
    let (a, b) = (bare(pair.0)?, bare(pair.1)?);
    Some((&words[a.0..a.1], &words[b.0..b.1]))
}

/// "Preview on the right half of the screen and TextEdit on the left": who stands left, who right, and whether
/// the request says nothing else. The names are only as they were said; whether they are apps is for others to see.
pub(crate) fn halves(words: &str) -> Option<((&str, &str), bool)> {
    let mut all: Vec<(usize, &str)> = vec![];
    for piece in words.split_whitespace() {
        let at = piece.as_ptr() as usize - words.as_ptr() as usize;
        let bare = piece.trim_end_matches([',', '.', ';', '!']);
        if !bare.is_empty() { all.push((at, bare)); }
        if bare.len() < piece.len() { all.push((at + bare.len(), ",")); }
    }
    const EDGE: &[&str] = &[",", "and", "then", "with", "while"];
    const LEAD: &[&str] = &["please", "can", "could", "you", "put", "open", "move", "place", "have", "show", "keep", "snap", "set", "me", "the", "my", "app", "window"];
    let said = |i: usize| all.get(i).map_or("", |w| w.1);
    let (mut left, mut right, mut used) = (None, None, vec![false; all.len()]);
    let mut from = 0;
    for i in 0..all.len() {
        if i < from || !matches!(said(i), "left" | "right") { continue; }
        let half = matches!(said(i + 1), "half" | "side" | "hand");
        let mut name_to = i;
        if name_to > from && said(name_to - 1) == "the" { name_to -= 1; }
        if name_to > from && matches!(said(name_to - 1), "on" | "to" | "in" | "at") { name_to -= 1; } else if !half { return None; }
        let mut end = i + 1 + usize::from(half);
        if said(end) == "side" { end += 1; }
        if matches!(said(end), "of" | "on") && matches!(said(end + 1), "the" | "my") && matches!(said(end + 2), "screen" | "display" | "desktop") { end += 3; }
        let mut start = (from..name_to).rev().find(|&k| EDGE.contains(&said(k))).map_or(from, |k| k + 1);
        while start < name_to && LEAD.contains(&said(start)) { used[start] = true; start += 1; }
        if start < name_to && matches!(said(name_to - 1), "app" | "window") { used[name_to - 1] = true; name_to -= 1; }
        if start >= name_to || name_to - start > 3 { return None; }
        let (a, b) = (all[start].0, all[name_to - 1]);
        let name = &words[a..b.0 + b.1.len()];
        let slot = if said(i) == "left" { &mut left } else { &mut right };
        if slot.replace(name).is_some() { return None; }
        used[start..end.min(all.len())].iter_mut().for_each(|u| *u = true);
        from = end;
    }
    let whole = all.iter().zip(&used).all(|(w, u)| *u || EDGE.contains(&w.1));
    Some(((left?, right?), whole))
}

pub(crate) fn recognizes(words: &str) -> bool { request(words).is_some() }

pub(crate) fn named_apps(words: &str) -> Vec<&str> {
    match request(words) {
        Some(Layout::Pair(a, b)) => vec![a, b],
        Some(Layout::Single { app: Some(a), .. } | Layout::Away(Some(a))) => vec![a],
        _ => vec![],
    }
}

pub(crate) fn plan(layout: Layout, windows: &[Entry], screens: &[Rect]) -> Option<Vec<(usize, Rect)>> {
    let screen = |[x, y, w, h]: Rect| screens.iter().position(|&[l, t, a, b]| (l..l + a).contains(&(x + w / 2.)) && (t..t + b).contains(&(y + h / 2.)));
    let named = |name: &str| {
        if name.is_empty() { return None; }
        let found: Vec<_> = windows.iter().enumerate().filter(|(_, w)| w.name.to_lowercase() == name || w.title.to_lowercase() == name).collect();
        // Several windows of that one app: the one in front of the others.
        (found.len() == 1 || found.iter().all(|(_, w)| w.name.to_lowercase() == name)).then(|| found.first().map(|f| f.0))?
    };
    if let Layout::Single { app, place } = layout {
        let i = match app { Some(a) => named(a)?, None => 0 };
        let here = screen(windows.get(i)?.rect)?;
        return Some(vec![(i, place.frame(*screens.get(here)?))]);
    }
    if let Layout::Away(app) = layout {
        let i = match app { Some(a) => named(a)?, None => 0 };
        return Some(vec![(i, windows.get(i)?.rect)]);
    }
    let ids = match layout {
        Layout::Pair(a, b) => {
            let (i, j) = (named(a)?, named(b)?);
            if i == j { return None; }
            vec![i, j]
        }
        Layout::Single { .. } | Layout::Away(_) => unreachable!(),
        Layout::Tile if (2..=12).contains(&windows.len()) => (0..windows.len()).collect(),
        Layout::Tile => return None,
        _ => vec![0],
    };
    let rect = windows.get(ids[0])?.rect;
    let here = screen(rect)?;
    if let Layout::Other(to) = layout {
        let index = match to { Some(i) if i != here => i, None if screens.len() == 2 => 1 - here, _ => return None };
        let [x, y, w, h] = *screens.get(index)?;
        return Some(vec![(0, [x, y, w.min(rect[2]), h.min(rect[3])])]);
    }
    let mut out = vec![];
    for (s, &[x, y, w, h]) in screens.iter().enumerate() {
        let group: Vec<_> = ids.iter().copied().filter(|&i| if matches!(layout, Layout::Tile) { screen(windows[i].rect) == Some(s) } else { s == here }).collect();
        let cols = (group.len() as f64).sqrt().ceil() as usize;
        for (n, &i) in group.iter().enumerate() {
            let a = (w / cols as f64).floor();
            let b = (h / group.len().div_ceil(cols) as f64).floor();
            out.push((i, [x + (n % cols) as f64 * a, y + (n / cols) as f64 * b, a, b]));
        }
    }
    (out.len() == ids.len()).then_some(out)
}

pub(crate) fn near(a: Rect, b: Rect) -> bool { a.into_iter().zip(b).all(|(x, y)| (x - y).abs() <= 2.) }

pub(crate) fn adjusted(p: Placement, factor: f64, win: &Entry, screens: &[Rect]) -> Option<Rect> {
    if win.number != p.number || !near(win.rect, p.after) { return None; }
    let r = std::array::from_fn(|i| (p.after[i] + factor * (p.after[i] - p.before[i])).round());
    let [x, y, w, h] = r;
    (w > 0. && h > 0. && !near(r, win.rect) && screens.iter().any(|&[l, t, a, b]| x >= l && y >= t && x + w <= l + a && y + h <= t + b)).then_some(r)
}

#[test]
fn two_apps_side_by_side() {
    for said in ["open calculator and textedit side by side", "put the calculator app and textedit side by side.", "open calculator next to textedit", "please open both calculator and textedit next to each other", "tile calculator and textedit side-by-side"] {
        assert_eq!(side_by_side(said), Some(("calculator", "textedit")), "{said}");
    }
    for said in ["open calculator and textedit", "put it next to notes", "open notes, mail and chess side by side", "what is side by side", "put this next to that", "open notes and write a list side by side with my plan for the next week"] {
        assert_eq!(side_by_side(said), None, "{said}");
    }
}

#[test]
fn who_stands_on_which_half() {
    for (said, pair, whole) in [
        ("put firefox on the left half of the screen and the dictionary app on the right half", ("firefox", "dictionary"), true),
        ("notes on the right and mail on the left please", ("mail", "notes"), false),
        ("open google chrome on the right side, visual studio code on the left side.", ("visual studio code", "google chrome"), true),
        ("preview right half, textedit left half", ("textedit", "preview"), true),
        ("open sunset.png from documents in preview and poem.txt in textedit, preview on the right half of the screen and textedit on the left half", ("textedit", "preview"), false),
    ] { assert_eq!(halves(said), Some((pair, whole)), "{said}"); }
    for said in ["put notes on the left", "turn left and then right", "is it right that he left", "put it on the left half", "move the left one to the left and the right one to the left"] { assert!(halves(said).is_none(), "{said}: {:?}", halves(said)); }
}

#[test]
fn arrange_named() {
    let screens = [[-900., 0., 900., 600.], [0., 0., 1200., 800.]];
    let mut wins: Vec<_> = ["Oak", "Elm", "Ash"].into_iter().map(|name| Entry { name: name.into(), title: String::new(), number: 1, rect: [10., 10., 400., 300.] }).collect();
    let run = |s| plan(request(s).unwrap(), &wins, &screens).unwrap();
    assert_eq!(run("put elm left and oak right"), [(1, [0., 0., 600., 800.]), (0, [600., 0., 600., 800.])]);
    assert_eq!(run("move this to the other screen")[0].1, [-900., 0., 400., 300.]);
    assert_eq!(run("move this to screen 1")[0].1, [-900., 0., 400., 300.]);
    assert!(request("make it full size").is_none());
    for s in ["minimize", "minimise this", "minimize the window", "minimize this window"] { assert!(matches!(request(s), Some(Layout::Away(None))), "{s}"); }
    for s in ["maximize", "maximise the window", "maximize it"] { assert!(matches!(request(s), Some(Layout::Full)), "{s}"); }
    assert_eq!(run("minimize oak"), vec![(0, wins[0].rect)]);
    assert!(plan(request("minimize all windows").unwrap(), &wins, &screens).is_none() && request("minimized").is_none() && request("minimize the risk in this contract").is_none());
    assert_eq!(run("maximize this window")[0].1, screens[1]);
    assert_eq!(run("tile these windows")[2].1, [0., 400., 600., 400.]);
    assert_eq!(run("put elm left"), [(1, [0., 0., 600., 800.])]);
    assert_eq!(run("put oak top right"), [(0, [600., 0., 600., 400.])]);
    assert_eq!(run("maximize elm"), [(1, [0., 0., 1200., 800.])]);
    wins.push(Entry { name: "Elm".into(), title: "second".into(), number: 9, rect: [20., 20., 400., 300.] });
    assert_eq!(plan(request("put elm left and oak right").unwrap(), &wins, &screens).unwrap()[0].0, 1);
    wins[2].title = "Elm".into();
    assert!(plan(request("put elm left and oak right").unwrap(), &wins, &screens).is_none());
}

#[test]
fn followup_window() {
    let screens = [[0., 0., 1200., 800.]];
    let p = Placement { number: 1, before: [100., 100., 600., 400.], after: screens[0] };
    let mut w = Entry { name: "Elm".into(), title: String::new(), number: 1, rect: p.after };
    assert_eq!(adjusted(p, -1., &w, &screens), Some(p.before));
    assert_eq!(adjusted(p, -0.5, &w, &screens), Some([50., 50., 900., 600.]));
    assert_eq!(adjusted(p, 1., &w, &screens), None);
    w.number = 2;
    assert_eq!(adjusted(p, -1., &w, &screens), None);
}
