//! The pages of the computer's own settings, by what people call them: "bluetooth settings",
//! "settings: night shift".

/// One page, and the words that lead to it.
#[derive(Clone, Debug, Default)]
pub struct Page {
    /// What opens it.
    pub address: String,
    pub names: Vec<String>,
    /// A thing on it, what else that is called, and the address of just that part.
    pub things: Vec<(String, Vec<String>, String)>,
}

/// What is asked for beside the word "settings". None when this is not about settings; empty for
/// the settings themselves.
pub fn asked(name: &str) -> Option<String> {
    let plain = super::files::plainly(name);
    let words: Vec<&str> = plain.split(|c: char| c.is_whitespace() || matches!(c, ':' | '>' | ',' | '"' | '“' | '”')).filter(|w| !w.is_empty()).collect();
    let about = |w: &&str| matches!(*w, "settings" | "setting" | "preferences" | "preference");
    if !words.iter().any(|w| about(&w)) { return None; }
    Some(words.into_iter().filter(|w| !about(w) && !matches!(*w, "system" | "the" | "my" | "for" | "of" | "in" | "mac" | "macos" | "computer" | "windows" | "pc" | "page" | "pane" | "and" | "&")).collect::<Vec<_>>().join(" "))
}

/// The words of a name in small letters: "LoginItems" and "Login Items" are the same.
fn words(name: &str) -> Vec<String> {
    let (mut out, mut word, mut last) = (vec![], String::new(), ' ');
    for c in name.chars() {
        if (!c.is_alphanumeric() || last.is_lowercase() && c.is_uppercase()) && !word.is_empty() { out.push(super::files::plainly(&std::mem::take(&mut word))); }
        if c.is_alphanumeric() { word.push(c); }
        last = c;
    }
    if !word.is_empty() { out.push(super::files::plainly(&word)); }
    const SMALL: &[&str] = &["extension", "ext", "settings", "setting", "preferences", "preference", "and", "the", "options", "to", "of", "a", "in", "your", "when"];
    if out.iter().any(|w| !SMALL.contains(&w.as_str())) { out.retain(|w| !SMALL.contains(&w.as_str())); }
    out
}
fn same(a: &str, b: &str) -> bool { a == b || a.len() > 3 && b.len() > 3 && a.trim_end_matches('s') == b.trim_end_matches('s') }

/// The page these words lead to, and whether they are its own name. None when they lead nowhere.
pub fn pick(pages: &[Page], said: &str) -> Option<(String, bool)> {
    let want = words(said);
    if want.is_empty() { return None; }
    let joined = want.concat();
    // All the words are in it, or it has them joined another way: "wifi" for "Wi-Fi", "air drop" for
    // "AirDrop". How many other words it has.
    let holds = |has: &[String]| -> Option<usize> {
        let run = (0..has.len()).find_map(|from| (from + 1..=has.len()).find(|to| same(&has[from..*to].concat(), &joined)).map(|to| has.len() - (to - from)));
        run.or_else(|| want.iter().all(|w| has.iter().any(|h| same(h, w))).then(|| has.len().saturating_sub(want.len())))
    };
    let mut best: Option<(usize, &str, bool)> = None;
    let mut offer = |rank: usize, address, own| if best.is_none_or(|b| rank < b.0) { best = Some((rank, address, own)); };
    for p in pages {
        let names: Vec<Vec<String>> = p.names.iter().map(|n| words(n)).collect();
        for name in &names {
            if let Some(others) = holds(name) { offer(if others == 0 { 0 } else { 100 + others }, p.address.as_str(), others == 0); }
        }
        let own = |w: &String| names.iter().flatten().any(|n| same(n, w));
        // These hold a bit of everything, in addition to where it really is.
        let besides = if ["Accessibility", "ControlCenter", "Headphone"].iter().any(|w| p.address.contains(w)) { 150 } else { 0 };
        for (title, others, address) in &p.things {
            let title = words(title);
            // The page's own name in it tells nothing more: "Sound volume" on the page Sound.
            let rest: Vec<String> = title.iter().filter(|w| !own(w) || want.iter().any(|x| same(x, w))).cloned().collect();
            let near = if words(address.rsplit('?').next().unwrap_or_default()).iter().any(|k| want.iter().any(|w| same(k, w))) { 0 } else { 1 };
            if let Some(more) = holds(&rest) { offer(200 + more * 10 + if more == 0 { besides * 2 / 3 } else { besides } + near, address, false); }
            let others: Vec<Vec<String>> = others.iter().map(|o| words(o)).collect();
            let among = |w: &String| title.iter().any(|t| same(t, w)) || others.iter().flatten().any(|o| same(o, w));
            if want.iter().any(own) && want.iter().all(|w| own(w) || among(w)) { offer(300 + besides + near, address, false); }
            if others.iter().any(|o| holds(o) == Some(0)) || want.iter().all(|w| others.iter().any(|o| o.len() == 1 && same(&o[0], w))) { offer(310 + besides + near, address, false); }
            if want.iter().all(among) { offer(400 + besides + near, address, false); }
        }
    }
    best.map(|(_, address, own)| (address.to_string(), own))
}

/// Where a system tells nothing about its pages: their addresses, and the words for each.
#[cfg(any(windows, target_os = "linux", test))]
fn listed(all: &[(&str, &str)], start: &str) -> Vec<Page> {
    all.iter().map(|(address, names)| Page { address: format!("{start}{address}"), names: names.split(", ").map(str::to_string).collect(), things: vec![] }).collect()
}
#[cfg(any(windows, test))]
pub fn windows() -> Vec<Page> {
    listed(&[("bluetooth", "bluetooth, devices"), ("network-wifi", "wifi, wireless"), ("network-status", "network, internet, ethernet"), ("network-vpn", "vpn"), ("network-proxy", "proxy"),
        ("network-mobilehotspot", "mobile hotspot, hotspot"), ("network-airplanemode", "airplane mode"), ("display", "display, screen, brightness, resolution, scale, monitor"), ("nightlight", "night light, night shift"),
        ("sound", "sound, volume, audio, speaker, output"), ("notifications", "notifications"), ("quiethours", "focus, do not disturb"), ("powersleep", "power, sleep, battery"), ("batterysaver", "battery saver"),
        ("storagesense", "storage, disk space"), ("multitasking", "multitasking, snap"), ("about", "about, device name, specifications"), ("printers", "printers, scanners"), ("mousetouchpad", "mouse, pointer"),
        ("devices-touchpad", "touchpad"), ("typing", "typing, keyboard, autocorrect"), ("personalization", "personalization"), ("personalization-background", "background, wallpaper"),
        ("colors", "colors, dark mode, theme, appearance, accent color"), ("lockscreen", "lock screen"), ("taskbar", "taskbar"), ("fonts", "fonts"), ("appsfeatures", "installed apps, apps"),
        ("defaultapps", "default apps, default browser"), ("startupapps", "startup apps, startup"), ("yourinfo", "your info, account"), ("signinoptions", "sign in options, password, pin, fingerprint"),
        ("dateandtime", "date and time, date, time, time zone, clock"), ("regionlanguage", "language, region"), ("speech", "speech"), ("gaming-gamemode", "game mode"), ("easeofaccess-display", "text size, accessibility"),
        ("easeofaccess-magnifier", "magnifier"), ("easeofaccess-narrator", "narrator"), ("privacy", "privacy"), ("privacy-microphone", "microphone"), ("privacy-webcam", "camera"), ("privacy-location", "location"),
        ("windowsupdate", "update, windows update"), ("windowsdefender", "security, virus protection"), ("recovery", "recovery, reset"), ("troubleshoot", "troubleshoot"), ("clipboard", "clipboard")], "ms-settings:")
}
#[cfg(any(target_os = "linux", test))]
pub fn gnome() -> Vec<Page> {
    listed(&[("wifi", "wifi, wireless"), ("network", "network, internet, ethernet, vpn, proxy"), ("bluetooth", "bluetooth"), ("display", "display, screen, resolution, scale, monitor, night light, night shift"),
        ("sound", "sound, volume, audio, speaker, output"), ("power", "power, sleep, battery"), ("multitasking", "multitasking, workspaces"), ("background", "appearance, dark mode, background, wallpaper"),
        ("applications", "apps, applications"), ("notifications", "notifications, do not disturb"), ("search", "search"), ("online-accounts", "online accounts, accounts"), ("sharing", "sharing"), ("mouse", "mouse, touchpad, pointer"),
        ("keyboard", "keyboard, shortcuts, keyboard shortcuts, typing"), ("printers", "printers"), ("universal-access", "accessibility, text size, zoom"), ("privacy", "privacy, location, camera, microphone, screen lock"),
        ("system", "system, language, region, date and time, time zone, users, about, update")], "gnome-control-center ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_asked_of_the_settings() {
        for (said, want) in [("bluetooth settings", Some("bluetooth")), ("Settings: Night Shift", Some("night shift")), ("system preferences", Some("")), ("the settings for the trackpad", Some("trackpad")),
            ("System Settings > Wi-Fi", Some("wi-fi")), ("bluetooth", None), ("Settlers", None)] { assert_eq!(asked(said).as_deref(), want, "{said}"); }
    }
    #[test]
    fn a_page_by_its_name_or_by_what_is_on_it() {
        let page = |address: &str, names: &[&str], things: &[(&str, &str)]| Page { address: address.into(), names: names.iter().map(|s| s.to_string()).collect(),
            things: things.iter().map(|(t, o)| (t.to_string(), o.split(", ").map(str::to_string).collect(), format!("{address}?{t}"))).collect() };
        let all = [page("displays", &["Displays"], &[("Display Brightness", "brighten, dimming"), ("Night Shift options", "night shift, warm")]), page("keyboard", &["KeyboardSettings"], &[("Adjust keyboard brightness in low light", "backlight")]),
            page("wifi", &["Wi-Fi", "WiFiSettings"], &[]), page("login", &["LoginItems"], &[("Open at Login", "startup")])];
        for (said, want) in [("wifi", Some(("wifi", true))), ("Wi-Fi", Some(("wifi", true))), ("display", Some(("displays", true))), ("brightness", Some(("displays?Display Brightness", false))),
            ("keyboard brightness", Some(("keyboard?Adjust keyboard brightness in low light", false))), ("night shift", Some(("displays?Night Shift options", false))), ("login items", Some(("login", true))),
            ("startup", Some(("login?Open at Login", false))), ("wi fi", Some(("wifi", true))), ("dimming the display", Some(("displays?Display Brightness", false))), ("firefox", None), ("", None)] {
            assert_eq!(pick(&all, said).as_ref().map(|(a, own)| (a.as_str(), *own)), want, "{said}");
        }
        assert_eq!(pick(&windows(), "dark mode").unwrap().0, "ms-settings:colors");
        assert_eq!(pick(&gnome(), "wi-fi").unwrap().0, "gnome-control-center wifi");
    }
}
