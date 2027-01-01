/// Is this a page, file or window of the person's, and not something the app can do? Such lists stand
/// in menus of their own, beside a few real commands, which have a shortcut or end in "…".
pub(super) fn whose(path: &[String]) -> bool {
    let Some((title, menus)) = path.split_last() else { return false };
    let list = |m: &String| {
        let m = m.to_lowercase();
        ["history", "bookmark", "favorites", "favourites", "recent", "profiles", "people", "verlauf", "lesezeichen", "historique", "signets", "historial", "marcadores", "cronologia", "preferiti", "histórico", "favoritos"].iter().any(|k| m.contains(k))
    };
    menus.iter().any(list) && !title.ends_with('…') && !title.ends_with("...") || title.contains(" — ") || title.chars().count() > 60
}

#[cfg(any(windows, target_os="linux", test))]
pub(super) mod native {
    use super::whose;
    use crate::engine::session::Command;
    use std::sync::mpsc;

    // Ordinary requests only see what has already arrived. Choosing still reads the live tree.
    #[derive(Default)]
    pub struct Snapshot {
        pending: Option<mpsc::Receiver<Vec<Command>>>,
        ready: Option<Vec<Command>>,
    }
    impl Snapshot {
        pub fn begin(&mut self, read: impl FnOnce() -> Option<Vec<Command>> + Send + 'static) {
            if self.pending.is_some() || self.ready.is_some() { return; }
            let (tx,rx) = mpsc::channel();
            self.pending = Some(rx);
            let _ = std::thread::Builder::new().spawn(move || { let _ = tx.send(read().unwrap_or_default()); });
        }
        pub fn cached(&mut self) -> Option<Vec<Command>> {
            if let Some(all) = self.pending.as_ref().and_then(|rx| rx.try_recv().ok()) { self.ready = Some(all); self.pending = None; }
            self.ready.as_ref().filter(|all| !all.is_empty()).cloned()
        }
    }

    // AT-SPI gives mnemonic;menu sequence;accelerator. Only the last is a shortcut.
    fn shortcut(binding: &str) -> String {
        let key = binding.rsplit(';').next().unwrap_or_default().trim().to_lowercase();
        key.split(['<', '>', '+']).map(str::trim).filter(|s| !s.is_empty()).map(|s| match s {
            "primary" | "control" | "ctl" => "ctrl", "mod1" => "alt", "backspace" | "back_space" => "backspace", _ => s,
        }).collect::<Vec<_>>().join("+")
    }

    #[test]
    fn desktop_accelerators() {
        assert_eq!(shortcut("Ctrl + W"), "ctrl+w");
        assert_eq!(shortcut("Alt+F4"), "alt+f4");
        assert_eq!(shortcut("q;<Alt>F:q;<Control>q"), "ctrl+q");
        assert_eq!(shortcut(";;<Primary><Shift>V"), "ctrl+shift+v");
        assert_eq!(shortcut("x;<Alt>F:x;"), "");
    }

    pub enum Part { Decoration, Frame, Bar, Group, Entry(String, bool, bool, bool) }
    use Part::*;

    // Only descend through window furniture to a menu bar. A document can have menus of its own.
    pub fn read<T>(root: T, mut inspect: impl FnMut(&T) -> Option<(Part, Vec<T>)>, binding: impl Fn(&T) -> Option<String>) -> Option<Vec<(Command,T)>> {
        let start = std::time::Instant::now();
        let mut stack = vec![(root, 0, true, None::<Vec<String>>)];
        let mut out = vec![];
        for _ in 0..1800 {
            let Some((el, depth, mut available, mut path)) = stack.pop() else { return (!out.is_empty()).then_some(out) };
            if start.elapsed().as_millis() > 1500 || depth > 16 { return None; }
            let Some((part, children)) = inspect(&el) else { continue };
            match part {
                Frame if path.is_none() && depth < 5 => (),
                Bar if path.is_none() => path = Some(vec![]),
                Group if path.is_some() => (),
                Entry(name, enabled, on, branch) if !name.trim().is_empty() => {
                    let Some(p) = &mut path else { continue };
                    p.push(name.trim().into());
                    available &= enabled;
                    if p.len() > 1 && !branch && children.len() <= 16 && children.iter().all(|child| matches!(inspect(child), Some((Decoration,_)))) {
                        let keys = binding(&el).as_deref().map(shortcut).unwrap_or_default();
                        out.push((Command { keys, own: whose(p), path:p.clone(), enabled:available, on, ..Default::default() },el));
                        continue;
                    }
                }
                _ => continue,
            }
            stack.extend(children.into_iter().rev().map(|c| (c, depth+1, available, path.clone())));
        }
        None
    }

    pub fn unique<T>(all: Vec<(Command,T)>, path: &[String]) -> Result<Option<T>,String> {
        let mut hits = all.into_iter().filter(|(c,_)| c.path == path);
        let (c,el) = hits.next().ok_or("The command disappeared")?;
        if hits.next().is_some() { return Err("More than one command has that name".into()); }
        Ok(c.enabled.then_some(el))
    }

    #[test]
    fn ordinary_requests_do_not_wait_for_menus() {
        let mut menu = Snapshot::default();
        let (send,wait) = mpsc::channel();
        menu.begin(move || { wait.recv().ok()?; Some(vec![Command::default()]) });
        assert!(menu.cached().is_none());
        send.send(()).unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while menu.cached().is_none() {
            assert!(std::time::Instant::now() < end);
            std::thread::yield_now();
        }
        assert_eq!(menu.cached().unwrap().len(),1);
    }

    #[test]
    fn portable_regression_disabled_parent_and_decorated_leaf() {
        let all = read(0, |i| Some(match i {
            0 => (Bar, vec![1,2]),
            1 | 2 => (Entry(format!("Group {i}"), *i == 2, false, true), vec![3]),
            3 => (Entry("Zoom".into(),true,false,false),vec![4]),
            _ => (Decoration, vec![]),
        }), |_| None).unwrap();
        assert!(!all[0].0.enabled);
        assert!(all[1].0.enabled);
    }

    #[test]
    fn only_unique_enabled_menu_leaves_can_run() {
        let all = read(0, |i| Some(match i {
            0 => (Frame, vec![1,2]), 1 => (Entry("Outside".into(),true,false,false), vec![]),
            2 => (Bar, vec![3]), 3 => (Entry("Vista".into(),true,false,true), vec![4]),
            4 => (Group, vec![5,6,7]),
            _ => (Entry(if *i == 7 {"Otro"} else {"Más"}.into(),*i != 7,true,false), vec![])
        }), |_| Some("Ctrl+W".into())).unwrap();
        assert_eq!(all[0].0.keys, "ctrl+w");
        assert_eq!(all.len(),3);
        assert!(unique(all.clone(), &["Vista".into(),"Más".into()]).is_err());
        assert_eq!(unique(all.clone(), &all[2].0.path).unwrap(),None);
        assert_eq!(unique(all[..1].to_vec(), &["Vista".into(),"Más".into()]).unwrap(),Some(5));
    }
}
