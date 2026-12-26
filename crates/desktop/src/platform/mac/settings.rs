//! The pages of System Settings. macOS keeps the words by which its own search finds each of them, in
//! every language, next to the page: that list is read here, so none has to be written down.
use super::*;
use crate::platform::pages::{self, Page};
use core_foundation::{base::{kCFAllocatorDefault, CFTypeID}, propertylist};
use std::path::Path;

const PAGES: &str = "/System/Library/ExtensionKit/Extensions";

fn list(path: &Path) -> Option<CFDictionary<CFString, CFType>> {
    let data = core_foundation::data::CFData::from_buffer(&std::fs::read(path).ok()?);
    let (it, _) = propertylist::create_with_data(data, propertylist::kCFPropertyListImmutable).ok()?;
    // SAFETY: a property list that was created here and is owned from now on.
    dictionary(&unsafe { CFType::wrap_under_create_rule(it as CFTypeRef) })
}
fn dictionary(of: &CFType) -> Option<CFDictionary<CFString, CFType>> {
    let is: CFTypeID = of.type_of();
    // SAFETY: it is a dictionary, and those of a property list have texts for keys.
    (is == CFDictionary::<CFString, CFType>::type_id()).then(|| unsafe { CFDictionary::wrap_under_get_rule(of.as_CFTypeRef() as _) })
}
fn text(of: &CFDictionary<CFString, CFType>, key: &str) -> Option<String> { of.find(CFString::new(key))?.downcast::<CFString>().map(|s| s.to_string()) }

/// The folders of the languages that this person reads, and of English, which a model writes.
fn languages() -> Vec<String> {
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" { fn CFLocaleCopyPreferredLanguages() -> CFTypeRef; }
    let _ = unsafe { kCFAllocatorDefault };
    // SAFETY: a list of texts that is owned here.
    let all: Vec<String> = unsafe {
        let list = CFLocaleCopyPreferredLanguages();
        if list.is_null() { vec![] } else { CFArray::<CFString>::wrap_under_create_rule(list as _).iter().take(2).map(|s| s.to_string()).collect() }
    };
    let mut out: Vec<String> = all.iter().flat_map(|l| [l.replace('-', "_"), l.split('-').next().unwrap_or_default().to_string()]).chain(["en".into()]).collect();
    let mut seen = std::collections::HashSet::new();
    out.retain(|l| seen.insert(l.clone()));
    out
}

fn page(dir: &Path, languages: &[String]) -> Option<Page> {
    let info = list(&dir.join("Contents/Info.plist"))?;
    let kind = dictionary(&*info.find(CFString::new("EXAppExtensionAttributes"))?)?;
    if !text(&kind, "EXExtensionPointIdentifier")?.starts_with("com.apple.Settings") { return None; }
    let id = text(&info, "CFBundleIdentifier")?;
    let address = format!("x-apple.systempreferences:{id}");
    // "com.apple.Login-Items-Settings.extension" and "LoginItems.appex" both tell its name.
    let own = id.split('.').rev().find(|part| !part.eq_ignore_ascii_case("extension")).unwrap_or_default().to_string();
    let mut names: Vec<String> = [Some(own), text(&info, "CFBundleDisplayName"), dir.file_stem().map(|s| s.to_string_lossy().into_owned())].into_iter().flatten().collect();
    names.dedup();
    let mut things = vec![];
    for language in languages {
        for file in std::fs::read_dir(dir.join(format!("Contents/Resources/{language}.lproj"))).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "searchTerms")) {
            let Some(parts) = list(&file) else { continue };
            let (keys, values) = parts.get_keys_and_values();
            for (key, value) in keys.into_iter().zip(values) {
                // SAFETY: both live as long as the dictionary they are in.
                let (part, of) = unsafe { (CFString::wrap_under_get_rule(key as _).to_string(), CFType::wrap_under_get_rule(value as _)) };
                let Some(rows) = dictionary(&of).and_then(|d| d.find(CFString::new("localizableStrings")).and_then(|r| r.downcast::<CFArray>())) else { continue };
                for row in rows.iter().filter_map(|r| dictionary(&unsafe { CFType::wrap_under_get_rule(*r) })) {
                    let others = text(&row, "index").unwrap_or_default().split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                    things.push((text(&row, "title").unwrap_or_default(), others, format!("{address}?{part}")));
                }
            }
        }
    }
    Some(Page { address, names, things })
}

/// The address of the page that these words lead to, and whether they are its name.
pub(super) fn find(words: &str) -> Option<(String, bool)> {
    let languages = languages();
    let all: Vec<Page> = std::fs::read_dir(PAGES).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "appex")).filter_map(|p| page(&p, &languages)).collect();
    pages::pick(&all, words)
}

/// What everyday words lead to on this Mac. Run by hand: cargo test pages_of_the_settings -- --ignored --nocapture
#[test]
#[ignore = "reads the real system"]
fn pages_of_the_settings() {
    for said in ["bluetooth", "wifi", "night shift", "dark mode", "brightness", "display", "sound", "volume", "notifications", "battery", "wallpaper", "software update", "storage", "keyboard",
        "trackpad", "language", "date and time", "time zone", "login items", "privacy", "microphone", "camera", "screen recording", "accessibility", "dock", "hot corners", "mouse", "mouse speed", "users", "printers", "vpn",
        "siri", "focus", "do not disturb", "screen saver", "lock screen", "airdrop", "sharing", "screen sharing", "default browser", "computer name", "text size", "zoom", "voiceover", "resolution",
        "refresh rate", "keyboard shortcuts", "network", "firewall", "about", "apple id", "firefox", "scroll direction", "tap to click", "startup"] {
        let t = Instant::now();
        println!("{said:20} {:?} in {:?}", find(said), t.elapsed());
    }
}
