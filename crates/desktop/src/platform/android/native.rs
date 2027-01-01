use super::*;
use crate::{agent, engine::session::{Desktop, Session}, keep_out, platform::{self, Identity, Pick}};
use std::{io::BufReader, os::unix::net::UnixStream, sync::{Mutex, OnceLock}, time::Duration};

type Link = BufReader<UnixStream>;

fn connect(suffix: &str) -> Result<Link> {
    use std::os::fd::{AsRawFd, FromRawFd};
    let name = std::env::var("OPENFALL_SOCKET").map_err(|_| LOST)? + suffix;
    let word = std::env::var("OPENFALL_WORD").map_err(|_| LOST)?;
    if name.len() > 100 || name.is_empty() || word.len() < 32 { return Err(LOST.into()); }
    // Abstract addresses have a leading zero and no trailing terminator.
    let socket = unsafe {
        let fd = libc::socket(libc::AF_UNIX, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0);
        if fd < 0 { return Err(LOST.into()); }
        let socket = UnixStream::from_raw_fd(fd);
        let mut addr: libc::sockaddr_un = std::mem::zeroed();
        addr.sun_family = libc::AF_UNIX as _;
        for (to,from) in addr.sun_path[1..].iter_mut().zip(name.bytes()) { *to = from as _; }
        let len = std::mem::offset_of!(libc::sockaddr_un, sun_path) + 1 + name.len();
        if libc::connect(socket.as_raw_fd(), (&addr as *const libc::sockaddr_un).cast(), len as _) != 0 {
            return Err(LOST.into());
        }
        let mut peer: libc::ucred = std::mem::zeroed();
        let mut size = std::mem::size_of_val(&peer) as libc::socklen_t;
        if libc::getsockopt(fd, libc::SOL_SOCKET, libc::SO_PEERCRED,
            (&mut peer as *mut libc::ucred).cast(), &mut size) != 0 || peer.uid != libc::geteuid() {
            return Err(LOST.into());
        }
        socket
    };
    let timeout = Some(Duration::from_secs(5));
    socket.set_read_timeout(timeout).map_err(|_| LOST)?;
    socket.set_write_timeout(timeout).map_err(|_| LOST)?;
    let mut io = BufReader::new(socket);
    exchange(&mut io,json!({"word":word}))?;
    // The service may be waiting for the person to unlock the phone.
    io.get_ref().set_read_timeout(None).map_err(|_| LOST)?;
    Ok(io)
}

pub(crate) fn completion(url: &str, headers: &[String], body: &Value, gate: &dyn Gate, line: &mut dyn FnMut(&str) -> Result<()>) -> Result<()> {
    gate.check()?;
    let mut io = connect(".model")?;
    let bytes = body.to_string();
    if bytes.len() > 4194304 { return Err("Request too large.".into()); }
    // Where it goes and what this service wants to be told. A key never comes from here: the app has it.
    let plain: Vec<_> = headers.iter().filter(|h| h.starts_with("anthropic-")).collect();
    let to = json!({"url":url,"headers":plain}).to_string() + "\n";
    io.get_mut().write_all(to.as_bytes()).map_err(|_| LOST)?;
    io.get_mut().write_all(&(bytes.len() as u32).to_be_bytes()).map_err(|_| LOST)?;
    io.get_mut().write_all(bytes.as_bytes()).map_err(|_| LOST)?;
    super::events(io,gate,line)
}

/// The app's own connection to the live voice service: it checks where it goes and adds the key.
pub(crate) fn live_link() -> Result<UnixStream> { connect(".live").map(BufReader::into_inner) }

fn call(request: Value) -> Result<Value> {
    static LINK: OnceLock<Mutex<Result<Link>>> = OnceLock::new();
    let mut link = LINK.get_or_init(|| Mutex::new(connect(""))).lock().map_err(|_| LOST)?;
    let result = exchange(link.as_mut().map_err(|_| LOST)?,request);
    if result.as_ref().err().map(String::as_str) == Some(LOST) { *link = Err(LOST.into()); }
    result
}

#[derive(Deserialize,Clone)]
struct App { label:String, package:String }

fn checked(app: &App) -> Result<()> {
    keep_out::rules().app(&app.package)?;
    keep_out::rules().app(&app.label)
}

fn launcher(name: &str) -> Result<App> {
    static APPS: OnceLock<Vec<App>> = OnceLock::new();
    if APPS.get().is_none() {
        let _ = APPS.set(serde_json::from_value(call(json!({"op":"apps"}))?).map_err(|_| LOST)?);
    }
    let apps = APPS.get().ok_or(LOST)?;
    let labels: Vec<_> = apps.iter().map(|a| a.label.clone()).collect();
    let pick = platform::exactly(name,&labels);
    let Pick::One(label) = pick else { return Err(platform::pick_error(name,pick,&labels)) };
    let mut found = apps.iter().filter(|a| a.label == label);
    let app = found.next().ok_or(LOST)?;
    if found.next().is_some() { return Err("More than one app has that name.".into()); }
    checked(app)?;
    Ok(app.clone())
}

pub fn resolve_name(name:&str) -> Result<String> { Ok(launcher(name)?.label) }
pub fn has_app(name:&str) -> bool { launcher(name).is_ok() }
pub fn default_browser_os() -> Option<String> { None }
pub fn open_folder_os(_: &str) -> Result<()> { Err("Desktop folders are unavailable on Android.".into()) }
pub fn open_url_os(url:&str, app:Option<&str>) -> Result<()> {
    let target = crate::net::navigation::normalize_url(url)?;
    keep_out::rules().url(&target.url)?;
    if !url.starts_with("https://") { return Err("Only HTTPS pages can be opened.".into()); }
    if keep_out::rules().active() && app.is_none() { return Err(keep_out::BLOCKED.into()); }
    let package = app.map(launcher).transpose()?.map(|a| a.package);
    call(json!({"op":"page","url":target.url,"package":package})).map(drop)
}
pub fn doctor() -> Result<String> { call(json!({"op":"front"})).map(|_| "Accessibility connected".into()) }
pub(crate) fn front_app() -> Option<String> { Some(front().ok()?.0.label) }
pub(in crate::platform) fn running(_:u32) -> Option<(u32,u64,std::path::PathBuf)> { None }

fn front() -> Result<(App,i32)> {
    let v = call(json!({"op":"front"}))?;
    let window = v["window"].as_i64().and_then(|n| i32::try_from(n).ok()).filter(|n| *n>=0).ok_or(BLOCK)?;
    let app:App = serde_json::from_value(v).map_err(|_| LOST)?;
    checked(&app)?;
    Ok((app,window))
}

#[derive(Default)]
pub struct Native {
    pub(in crate::platform) bound: Option<Identity>,
    label:String,
    screen:Option<screen::Screen>,
    copied:Option<String>,
}

impl Native {
    pub fn identity(&self) -> Result<Identity> {
        let (app,window) = front()?;
        Ok(Identity::new(0,0,app.package.into(),window.to_string()))
    }
}
impl Desktop for Native {
    fn document_url(&self) -> Option<String> {
        if !platform::is_browser(&self.label) { return None; }
        let bound = self.bound.as_ref()?;
        let package = bound.executable.to_str()?;
        let window: i32 = bound.window.parse().ok()?;
        let v = call(json!({"op":"url","package":package,"window":window})).ok()?;
        crate::platform::clean_page_url(v.as_str()?)
    }
    fn attach(&mut self, app:Option<&str>) -> Result<()> {
        self.screen = None;
        self.bound = None;
        let (now,window) = front()?;
        if let Some(name) = app {
            if launcher(name)?.package != now.package { return Err("Bring that app to the front.".into()); }
        }
        self.label = now.label;
        self.bound = Some(Identity::new(0,0,now.package.into(),window.to_string()));
        Ok(())
    }
    fn app(&self) -> String { self.label.clone() }
    fn read(&mut self) -> Result<Vec<Node>> {
        let bound = self.bound.as_ref().ok_or(BLOCK)?;
        let package = bound.executable.to_str().ok_or(BLOCK)?;
        let window:i32 = bound.window.parse().map_err(|_| BLOCK)?;
        self.screen = None;
        let screen = screen::Screen::read(package,window,call)?;
        let nodes = screen.nodes();
        self.screen = Some(screen);
        Ok(nodes)
    }
    fn truncation(&self) -> crate::engine::session::Truncation { self.screen.as_ref().map(|s| s.left_out).unwrap_or_default() }
    fn every(&mut self, want:&dyn Fn(&Node)->bool, most:usize) -> Result<(Vec<Node>,bool)> {
        let (mut hits, all) = self.screen.as_ref().ok_or(BLOCK)?.whole(call)?;
        hits.retain(|n| want(n));
        let all = all && hits.len() <= most;
        hits.truncate(most);
        Ok((hits, all))
    }
    fn bring(&mut self, want:&dyn Fn(&Node)->bool, nth:usize) -> Result<Option<bool>> {
        let screen = self.screen.as_ref().ok_or(BLOCK)?;
        let Some(n) = screen.whole(call)?.0.into_iter().filter(|n| want(n)).nth(nth) else { return Ok(None) };
        screen.bring(&n,call).map(Some)
    }
    fn instance(&self) -> Result<Option<Identity>> { self.identity().map(Some) }
    fn in_front(&self) -> bool { self.bound.is_some() && self.identity().ok() == self.bound }
    fn rebind(&mut self) -> Result<()> {
        let now = self.identity()?;
        if !self.bound.as_ref().is_some_and(|b| b.same_process(&now)) { return Err(BLOCK.into()); }
        self.screen = None;
        self.bound = Some(now);
        Ok(())
    }
    fn perform(&mut self,index:Option<usize>,op:&Op) -> Result<()> {
        let screen = self.screen.take().ok_or(BLOCK)?;
        if let Op::Key(key) = op {
            if system_key(&key.to_ascii_lowercase()).is_some() && keep_out::rules().active() {
                return Err(keep_out::BLOCKED.into());
            }
            match screen::clipboard_key(key) {
                Some('c') => {
                    self.copied = None;
                    let copied = call(screen.action(index,op)?)?;
                    let text = copied.as_str().filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
                        .ok_or("Select text in a readable field and copy it first.")?;
                    if crate::providers::redact::scrub(text) != text {
                        return Err("That selection appears to contain a password or key. Copy it yourself.".into());
                    }
                    self.copied = Some(text.to_owned());
                    return Ok(());
                }
                Some('v') => {
                    let text = self.copied.as_ref().ok_or("Select text in a readable field and copy it first.")?;
                    if let Ok(site) = crate::net::navigation::normalize_url(text) { keep_out::rules().url(&site.url)?; }
                    return screen.perform(index,&Op::Type(text.clone()),call);
                }
                _ => {}
            }
        }
        screen.perform(index,op,call)
    }
    fn capture(&mut self,full:bool) -> Result<crate::capture::shot::Shot> {
        self.screen.as_ref().ok_or(BLOCK)?.picture(call,full)
    }
    fn capture_rgb(&mut self) -> Result<(crate::capture::shot::Rgb, [f64; 4])> {
        self.screen.as_ref().ok_or(BLOCK)?.picture_rgb(call)
    }
    fn hit(&mut self,x:f64,y:f64) -> Option<Node> { self.screen.as_ref()?.hit((x,y)).cloned() }
    fn focused_text(&mut self) -> Option<crate::engine::session::FocusedText> {
        let bound = self.bound.as_ref()?;
        let package = bound.executable.to_str()?;
        let window: i32 = bound.window.parse().ok()?;
        let v = call(json!({"op":"focused_text","package":package,"window":window})).ok()?;
        parse_focused_text(&v)
    }
    fn set_text_range(&mut self, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>) -> Result<()> {
        let bound = self.bound.as_ref().ok_or(BLOCK)?;
        let package = bound.executable.to_str().ok_or(BLOCK)?;
        let window: i32 = bound.window.parse().map_err(|_| BLOCK)?;
        call(focused_select_request(package, window, before, range)?).map(drop)
    }
    fn replace_selection(&mut self, field: &crate::engine::session::FocusedText, with: &str, method: crate::engine::session::Replacement) -> Result<bool> {
        if method != crate::engine::session::Replacement::Selected { return Ok(false); }
        self.replace_text_range(field, field.range.clone(), with)?;
        Ok(true)
    }
    fn replace_text_range(&mut self, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>, with: &str) -> Result<()> {
        let bound = self.bound.as_ref().ok_or(BLOCK)?;
        let package = bound.executable.to_str().ok_or(BLOCK)?;
        let window: i32 = bound.window.parse().map_err(|_| BLOCK)?;
        call(focused_replace_request(package, window, before, range, with)?).map(drop)
    }
    fn user_idle(&self) -> Option<Duration> { parse_idle(&call(json!({"op":"idle"})).ok()?) }
    fn local_fact(&self, fact: crate::platform::facts::Fact, stop: &dyn Fn() -> bool) -> Option<String> {
        if stop() { return None; }
        let kind = match fact {
            crate::platform::facts::Fact::Battery => "battery",
            crate::platform::facts::Fact::Disk => "disk",
            crate::platform::facts::Fact::Memory => "memory",
            crate::platform::facts::Fact::Clipboard => "clipboard",
        };
        format_fact(fact, &call(json!({"op":"fact","kind":kind})).ok()?)
    }
    fn own_mouse(&self) -> Option<bool> { Some(true) }
    fn hands(&mut self) -> Result<Box<dyn crate::engine::session::Hands>> {
        if !self.screen.as_ref().ok_or(BLOCK)?.clean() { return Err(BLOCK.into()); }
        let bound = self.bound.as_ref().ok_or(BLOCK)?;
        let window:i32 = bound.window.parse().map_err(|_| BLOCK)?;
        Ok(Box::new(super::hands::Quick::new(connect(".play")?,bound.executable.to_str().ok_or(BLOCK)?,window)?))
    }
    fn click_at(&mut self,x:f64,y:f64,_:bool) -> Result<()> {
        call(self.screen.take().ok_or(BLOCK)?.gesture(None,(x,y),None)?).map(drop)
    }
    fn gesture(&mut self,kind:crate::engine::risk::Gesture,from:(f64,f64),to:Option<(f64,f64)>,gate:&dyn Gate) -> Result<()> {
        gate.check()?;
        call(self.screen.take().ok_or(BLOCK)?.gesture(Some(kind),from,to)?).map(drop)
    }
    // Android tells nobody what runs. The list of recent apps shows it, and that is looked at when it closes.
    fn running(&self, name: &str) -> Option<String> { launcher(name).ok().map(|a| a.label) }
    fn quit(&mut self, name: &str, _: &str, _: &dyn Fn() -> bool) -> Result<bool> {
        let app = launcher(name)?;
        match call(json!({"op":"quit","package":app.package,"label":app.label}))?.as_str() {
            Some("closed") => { self.bound = None; self.screen = None; Ok(true) }
            Some("absent") => Err(format!("{} is not open.", app.label)),
            _ => Err(format!("{} stayed open. Push it away in the recent apps.", app.label)),
        }
    }
    fn open(&mut self,name:&str) -> Result<()> {
        let app = launcher(name)?;
        call(json!({"op":"open","package":app.package}))?;
        self.attach(Some(name))
    }
    fn read_web(&mut self, urls: &[String], time: Duration, enough: usize, stop: &dyn Fn() -> bool) -> Vec<Result<crate::net::fetch::Got>> {
        let mut out = Vec::with_capacity(urls.len());
        let mut ok_count = 0usize;
        let ms = time.as_millis().clamp(1000, 15000) as u64;
        let no_redirect = keep_out::rules().sites();
        for raw in urls {
            if stop() { out.push(Err("Stopped".into())); continue; }
            if ok_count >= enough { out.push(Err("not needed".into())); continue; }
            let got = (|| {
                let norm = crate::net::navigation::normalize_url(raw)?.url;
                keep_out::rules().url(&norm)?;
                if !crate::net::search::readable(&norm) {
                    return Err(format!("{} does not let programs read it", crate::net::search::site(&norm)));
                }
                let mut io = connect(".fetch")?;
                let data = exchange(&mut io, json!({"op":"fetch","url":norm,"time_ms":ms,"no_redirect":no_redirect}))?;
                parse_fetch(&data)
            })();
            if got.is_ok() { ok_count += 1; }
            out.push(got);
        }
        out
    }
    fn home(&self) -> Option<std::path::PathBuf> {
        // Only what the person chose for forms may be given to a page, never the app's own files.
        std::env::var_os("OPENFALL_HOME").map(|h| std::path::PathBuf::from(h).join("resume"))
    }
    fn ensure_resume(&mut self, gate: &dyn Gate) -> Result<()> {
        ensure_resume_with(gate, call)
    }
    fn resumes(&self, stop: &dyn Fn() -> bool) -> Vec<(std::path::PathBuf, String)> {
        if stop() { return vec![]; }
        let Ok(v) = call(json!({"op": "resume_get"})) else { return vec![]; };
        parse_resume_entry(&v, stop).into_iter().collect()
    }
    fn pick_in_system_picker(&mut self, path: &std::path::Path, gate: &dyn Gate) -> Result<Option<bool>> {
        gate.check()?;
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.is_empty() { return Ok(Some(false)); }
        let origin = self.bound.as_ref().and_then(|b| b.executable.to_str()).unwrap_or("");
        let res = call(json!({"op": "pick_file", "name": name, "origin_package": origin}))?;
        Ok(Some(res["picked"].as_bool() == Some(true)))
    }
}

pub(crate) fn edit_selection(
    session: &mut Session,
    gate: &dyn Gate,
    text: &str,
    model: &mut dyn crate::providers::Model,
) -> Result<Option<agent::Outcome>> {
    if !selection_edit_wish(text) { return Ok(None); }
    session.attach(None, gate)?;
    let (app, window) = front()?;
    let data = call(json!({"op": "selection", "package": app.package, "window": window}))?;
    let Some(selected) = parse_selection(&data) else { return Ok(None); };
    if matches!(selected, SelectedText::Editable(_)) {
        let _ = session.observe(None, gate);
    }
    apply_selection_edit(session, selected, text, gate, model).map(Some)
}

pub(crate) fn direct(session:&mut Session, gate:&dyn Gate, text:&str) -> Result<Option<agent::Outcome>> {
    if crate::voice::typing::command(text) == Some(crate::voice::typing::Command::Start) {
        let message = session.dictate(gate)?;
        session.finish(&message);
        return Ok(Some(agent::Outcome { message, ok: true }));
    }
    // "Could you turn it up for me", "awaz badhao".
    let english = agent::words::normalize(text);
    let mut ways = agent::opening::less_and_less(text);
    ways.extend(english.as_deref());
    if let Some(what) = ways.iter().find_map(|t| crate::platform::setting::requested(t)) {
        session.begin_acting()?;
        let message = run_setting(&what, gate, call)?;
        session.finish(&message);
        return Ok(Some(agent::Outcome { message, ok: true }));
    }
    if let Some(down) = ways.iter().find_map(|t| agent::shortcuts::to_an_end(t)).filter(|_| !keep_out::rules().active()) {
        let (app, window) = front()?;
        call(json!({"op":"tree","package":app.package,"window":window}))?;
        let got = call(json!({"op":"edge","package":app.package,"window":window,"down":down}))?;
        // Without anything that scrolls by itself, looking is needed.
        if got["found"].as_bool() == Some(true) {
            session.begin_acting()?;
            let message = match (got["end"].as_bool(), down) { (Some(true), true) => "At the bottom 👇", (Some(true), false) => "At the top 👆", _ => "It keeps going, so I stopped here." };
            session.finish(message);
            return Ok(Some(agent::Outcome { message: message.into(), ok: true }));
        }
    }
    let request = if let Some(command) = shortcut(text).or_else(|| ways.iter().find_map(|t| shortcut(t))) {
        if keep_out::rules().active() { return Err(keep_out::BLOCKED.into()); }
        command
    } else if let Some(name) = agent::early::app(text,&has_app) {
        let app = launcher(&name)?;
        json!({"op":"open","package":app.package})
    } else { return Ok(None) };
    session.begin_acting()?;
    let map = request["op"] == "map";
    let message = match dispatch(request, text, session.approve, gate, call) {
        // No map on this phone: the web has one.
        Err(_) if map && gate.check().is_ok() => return Ok(None),
        done => done?,
    };
    session.finish(message);
    Ok(Some(agent::Outcome {message:message.into(),ok:true}))
}
