// Only the bar can start or stop the ordinary engine. Nothing is queued on disk.
use super::*;
use serde_json::{json, Value};
use std::{sync::{Arc, Mutex, mpsc}, time::{Duration, Instant}};

const LOST: &str = "The computer is asleep, off or out of reach.";
const ENDED: &str = "This task has ended.";
const WAIT: Duration = Duration::from_secs(180);

struct Task {
    id: String,
    owner: Member,
    status: Value,
    question: Option<(u64, Instant)>,
    last: u64,
    sensitive: bool,
}

fn words(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 4096 && !s.chars().any(|c| c.is_control() || matches!(c,'\u{2028}'|'\u{2029}'))
}

fn private(s: &str) -> bool {
    let low = s.to_ascii_lowercase();
    crate::engine::session::place::private_words(s)
        || ["password","passcode","passphrase","secret","api key","api_key","private key","access key","token","verification code","one-time","credential"]
            .iter().any(|w| low.contains(w))
        || crate::agent::diary::clean(s) != s
}

impl Task {
    fn update(&mut self, v: &Value) {
        if v["id"] != self.id || self.status["done"].is_string() { return; }
        if let Some(done) = v["done"].as_str() {
            self.question = None;
            if private(done) { self.sensitive = true; }
            self.status = json!({"done": if self.sensitive { "Check the result on the computer." } else { done }});
        } else if let Some(n) = v["confirm"]["n"].as_u64().filter(|n| *n > self.last) {
            self.last = n;
            let q = &v["confirm"];
            let text = format!("{} {}", q["question"].as_str().unwrap_or(""), q["about"].as_str().unwrap_or(""));
            if self.sensitive || private(&text) || text.trim().is_empty() {
                self.sensitive = true;
                self.status = json!({"step":"This step is private. Stop and use the computer."});
                self.question = None;
            } else {
                self.question = Some((n, Instant::now()));
                self.status = json!({"confirm":q});
            }
        } else if self.question.is_some_and(|(n,_)| v["settled"] == n) {
            self.question = None;
            self.status = json!({"step":"Working…"});
        } else if let Some(step) = v["step"].as_str().filter(|_| self.question.is_none()) {
            if private(step) { self.sensitive = true; }
            self.status = json!({"step": if self.sensitive { "Working…" } else { step }});
        }
    }

    fn input(&mut self, peer: &Member, id: &str, line: &str) -> Result<Option<Value>> {
        if peer != &self.owner || id != self.id { return Err(ENDED); }
        if self.status["done"].is_string() || line.is_empty() { return Ok(None); }
        let message = if line == "stop" {
            self.status = json!({"done":"Stopped."});
            json!({"id":id,"stop":true})
        } else if let Some(text) = line.strip_prefix("\x01more ").or_else(|| line.strip_prefix("\x01perhaps ")).filter(|s| words(s)) {
            self.status = json!({"step":"Working…"});
            self.sensitive |= private(text);
            json!({"id":id,"more":text,"ambient":line.starts_with("\x01perhaps ")})
        } else if let Some((n, when)) = self.question {
            if when.elapsed() >= WAIT || (line != format!("\x01yes {n}") && line != format!("\x01no {n}")) { return Ok(None); }
            self.status = json!({"step":"Working…"});
            json!({"id":id,"answer":line,"n":n})
        } else { return Ok(None) };
        self.question = None;
        Ok(Some(message))
    }
}

fn preview(desk: &mut dyn crate::engine::session::Desktop) -> Option<String> {
    use crate::{capture::shot, engine::risk};
    desk.attach(None).ok()?;
    let identity = desk.instance().ok()??;
    let safe = |d: &mut dyn crate::engine::session::Desktop| -> Option<()> {
        let nodes = d.read().ok()?;
        let cut = d.truncation();
        if !d.in_front() || d.moved_on() || d.instance().ok()?? != identity || cut.truncated || cut.empty_web
            || nodes.is_empty() || private(&d.app()) || crate::engine::session::place::private_controls(&nodes)
            || d.document_url().is_some_and(|u| private(&u))
            || nodes.iter().any(|n| risk::secret(n) || private(&n.name) || private(&n.value))
        { return None; }
        Some(())
    };
    safe(desk)?;
    if !desk.pictured() { return None; }
    let (image, rect) = desk.capture_rgb().ok()?;
    safe(desk)?;
    let jpeg = image.fit(320).shot(rect,true).ok()?.jpeg;
    (jpeg.len() <= 40000).then(|| shot::base64(&jpeg))
}

fn picture() -> Option<String> {
    if cfg!(test) { return None; }
    let rules = crate::keep_out::current();
    let mut desk = crate::keep_out::guarded(Box::<crate::platform::Native>::default(),&rules);
    preview(&mut desk)
}

#[cfg(target_os = "linux")]
pub(crate) fn awake() -> bool {
    login_state().is_some_and(|info| info.lines().any(|l| l == "Active=yes") && info.lines().any(|l| l == "LockedHint=no"))
}
/// What the system says of this session. None where it knows of none.
#[cfg(target_os = "linux")]
pub(crate) fn login_state() -> Option<String> {
    let id = std::env::var("XDG_SESSION_ID").ok().filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric())).unwrap_or_else(|| "self".into());
    let out = Command::new("loginctl").args(["show-session", &id, "-p", "LockedHint", "-p", "Active"])
        .stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(windows)]
pub(crate) fn awake() -> bool {
    #[link(name="user32")]
    extern "system" {
        fn OpenInputDesktop(flags:u32, inherit:i32, access:u32) -> isize;
        fn CloseDesktop(desk:isize) -> i32;
        fn GetUserObjectInformationW(desk:isize, index:i32, data:*mut u16, size:u32, needed:*mut u32) -> i32;
    }
    unsafe {
        let desk = OpenInputDesktop(0,0,1);
        if desk == 0 { return false; }
        let mut name = [0u16;128];
        let ok = GetUserObjectInformationW(desk,2,name.as_mut_ptr(),256,std::ptr::null_mut());
        CloseDesktop(desk);
        ok != 0 && String::from_utf16_lossy(&name).trim_end_matches('\0').eq_ignore_ascii_case("default")
    }
}

#[cfg(not(any(windows,target_os="linux")))]
pub(crate) fn awake() -> bool { cfg!(target_os="macos") } // The Mac bar checks lock and sleep notifications.

fn send(ch: &mut relay::Channel, value: Value) -> Result<()> {
    ch.send(&serde_json::to_vec(&value).map_err(|_| LOST)?)
}
fn read(ch: &mut relay::Channel) -> Result<Value> {
    serde_json::from_slice(&ch.receive()?).map_err(|_| LOST)
}

// The bar handles local removal immediately. Also notice a terminal removal or a
// session lock while the phone has no connection.
fn watch(path: PathBuf, state: Arc<Mutex<Option<Task>>>, peer: Member, id: String) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        if !state.lock().unwrap().as_ref().is_some_and(|t| t.id == id && t.status["done"].is_null()) { return; }
        if !awake() || !Local::may_run(&path,&peer) {
            let mut guard = state.lock().unwrap();
            if let Some(task) = guard.as_mut().filter(|t| t.id == id) {
                if let Ok(Some(stop)) = task.input(&peer,&id,"stop") { event("phone",stop); }
            }
            return;
        }
    });
}

pub(super) fn host(path: PathBuf) -> relay::Handler {
    let state = Arc::new(Mutex::new(None::<Task>));
    let bar = state.clone();
    std::thread::spawn(move || {
        while let Ok(s) = line() {
            if s.is_empty() { break; }
            if let Ok(v) = serde_json::from_str(&s) {
                if let Some(task) = bar.lock().unwrap().as_mut() { task.update(&v); }
            }
        }
        std::process::exit(0)
    });
    handler(path,state,|msg| event("phone",msg))
}

fn handler(path: PathBuf, state: Arc<Mutex<Option<Task>>>, notify: impl Fn(Value) + Send + Sync + 'static) -> relay::Handler {
    Arc::new(move |mut ch| {
        let ticket = hex(&relay::room()?);
        send(&mut ch, json!({"ticket":ticket}))?;
        let mut first = true;

        loop {
            let request = read(&mut ch)?;
            let id = request["id"].as_str().ok_or(ENDED)?;
            let line = request["line"].as_str().unwrap_or("");
            if !Local::may_run(&path,&ch.peer) { return Err(ENDED); }
            let locked = !cfg!(test) && (first || !line.is_empty() && line != "stop") && !awake();
            let mut reply = {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(text) = request["start"].as_str() {
                    if !first || id != ticket || !words(text) { return Err(ENDED); }
                    if locked {
                        json!({"done":"The computer is locked or cannot verify that it is awake."})
                    } else if guard.as_ref().is_some_and(|t| !t.status["done"].is_string()) {
                        json!({"done":"A phone task is already running."})
                    } else {
                        let status = json!({"step":"Starting…"});
                        *guard = Some(Task {id:id.into(), owner:ch.peer.clone(), status:status.clone(), question:None, last:0, sensitive:private(text)});
                        if !cfg!(test) { watch(path.clone(),state.clone(),ch.peer.clone(),id.to_owned()); }
                        notify(json!({"id":id,"name":ch.peer.name,"start":text}));
                        status
                    }
                } else if let Some(task) = guard.as_mut().filter(|t| t.owner == ch.peer && t.id == id) {
                    if locked {
                        if let Some(action) = task.input(&ch.peer,id,"stop")? { notify(action); }
                    } else if line != "picture" {
                        if let Some(action) = task.input(&ch.peer,id,line)? { notify(action); }
                    }
                    task.status.clone()
                } else { json!({"done":ENDED}) }
            };
            if line == "picture" && reply["done"].is_null() {
                let sensitive = state.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_none_or(|t| t.id != id || t.sensitive);
                let image = if sensitive { None } else { picture() };
                if !Local::load(&path)?.permits(&ch.peer) { return Err(ENDED); }
                let guard = state.lock().unwrap_or_else(|e| e.into_inner());
                let task = guard.as_ref().filter(|t| t.owner == ch.peer && t.id == id).ok_or(ENDED)?;
                reply = task.status.clone();
                if !task.sensitive && reply["done"].is_null() { reply["picture"] = json!(image.unwrap_or_default()); }
            }
            first = false;
            let done = reply["done"].is_string();
            if (done || reply["confirm"].is_object()) && !Local::may_run(&path,&ch.peer) { return Err(ENDED); }
            send(&mut ch, reply)?;
            if done { return Ok(()); }
        }
    })
}

pub(super) fn phone(path: &Path) -> Result<()> {
    let text = line()?;
    if text == "stop" { return Err("Stopped."); }
    if !words(&text) { return Err("Use one line under 4096 bytes."); }
    let (tx,rx) = mpsc::sync_channel(8);
    std::thread::spawn(move || {
        while let Ok(s) = line() {
            if s.is_empty() || tx.send(s).is_err() { break; }
        }
    });
    let connect = || {
        let mut ch = relay::task_channel(path).map_err(|_| LOST)?;
        let hello = read(&mut ch)?;
        if hello["done"] == "This device cannot run phone tasks." { return Err("This device cannot run phone tasks."); }
        if hello["done"].is_string() { return Err("Turn on tasks for this device on the computer."); }
        Ok((ch, hello["ticket"].as_str().ok_or(LOST)?.to_owned()))
    };
    let (mut ch,id) = connect()?;
    if !matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)) { return Err("Stopped."); }
    let mut request = json!({"id":id,"start":text});
    let mut shown = 0;
    let mut previous = Value::Null;
    let mut lost = None;
    let mut stopping = false;
    loop {
        let response = send(&mut ch,request).and_then(|_| read(&mut ch));
        // On reconnect ask only about the original run. Never resend work or a yes.
        if let Ok(mut status) = response {
            if let Some(pic) = status.as_object_mut().and_then(|obj| obj.remove("picture")) {
                eprintln!("\x01picture {}",pic.as_str().unwrap_or(""));
            }
            lost = None;
            if let Some(done) = status["done"].as_str() { println!("{done}"); return Ok(()); }
            if status != previous {
                if shown != 0 { eprintln!("\x01settled {shown}"); }
                shown = status["confirm"]["n"].as_u64().unwrap_or(0);
                if shown != 0 { eprintln!("\x01confirm {}", status["confirm"]); }
                else if let Some(step) = status["step"].as_str() { eprintln!("\x01status {}", step.replace(['\n','\r','\x01'], " ")); }
                previous = status;
            }
        } else {
            let since = lost.get_or_insert_with(Instant::now);
            if shown != 0 { eprintln!("\x01settled {shown}"); shown = 0; }
            eprintln!("\x01status {LOST}");
            previous = Value::Null;
            while since.elapsed() < WAIT {
                if let Ok((new,_)) = connect() { ch = new; break; }
                std::thread::sleep(Duration::from_secs(1));
            }
            if since.elapsed() >= WAIT { return Err(LOST); }
            // A lost acknowledgement can only be retried for Stop.
            stopping |= rx.try_iter().any(|s| s == "stop");
            request = json!({"id":id,"line":if stopping { "stop" } else { "" }});
            continue;
        }
        let line = match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(line) => line,
            Err(mpsc::RecvTimeoutError::Timeout) => String::new(),
            Err(_) => return Ok(()),
        };
        stopping |= line == "stop";
        request = json!({"id":id,"line":line});
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_answer_is_for_one_step_on_one_phone() {
        let phone = Identity::new("Pocket").unwrap().member();
        let other = Identity::new("Pocket").unwrap().member();
        let mut task = Task { id:"one".into(), owner:phone.clone(), question:None, last:0, sensitive:false, status:Value::Null };
        let ask = |n| json!({"id":"one","confirm":{"question":"Delete this draft?","n":n,"about":"Draft"}});
        task.update(&ask(1));
        assert!(task.input(&other,"one","\x01yes 1").is_err());
        assert!(task.input(&phone,"two","\x01yes 1").is_err());
        assert!(task.input(&phone,"one","\x01yes 1 all").unwrap().is_none());
        task.update(&ask(2));
        assert!(task.input(&phone,"one","\x01yes 1").unwrap().is_none());
        assert!(task.input(&phone,"one","\x01yes 2").unwrap().is_some());
        task.update(&ask(2));
        assert!(task.input(&phone,"one","\x01yes 2").unwrap().is_none());
        task.update(&ask(3));
        task.question.as_mut().unwrap().1 -= WAIT;
        assert!(task.input(&phone,"one","\x01yes 3").unwrap().is_none());
        task.update(&ask(4));
        assert!(task.input(&phone,"one","\x01more change course").unwrap().is_some());
        assert!(task.input(&phone,"one","\x01yes 4").unwrap().is_none());
        task.update(&ask(5));
        assert!(task.input(&phone,"one","stop").unwrap().is_some());
        task.update(&ask(6));
        assert!(task.input(&phone,"one","\x01yes 6").unwrap().is_none());
        assert_eq!(task.status["done"],"Stopped.");
    }

    #[test]
    fn link_rejects_control_input_and_hides_sensitive_output() {
        assert!(!words("read\n\x01yes 1"));
        assert!(!words("\x01auto on"));
        let mut task = Task { id:"one".into(), owner:Identity::new("Slate").unwrap().member(), question:None, last:0, sensitive:false, status:Value::Null };
        task.update(&json!({"id":"one","confirm":{"n":1,"question":"Use password ABC?"}}));
        assert!(task.question.is_none());
        task.update(&json!({"id":"one","done":"The API key is ABC"}));
        assert!(!task.status.to_string().contains("ABC"));
    }
}

#[test]
fn link_preview_requires_one_safe_complete_window() {
    use crate::{capture::shot::Rgb, engine::session::{Desktop, Node, Op, Truncation}, platform::Identity};
    struct Window { mode: &'static str, captured: bool }
    impl Desktop for Window {
        fn attach(&mut self, _: Option<&str>) -> std::result::Result<(),String> { Ok(()) }
        fn app(&self) -> String { if self.mode == "private_title" { "Firefox Private Browsing".into() } else { "Paper".into() } }
        fn document_url(&self) -> Option<String> { (self.mode == "private_url").then(|| "https://example.org/?token=abc".into()) }
        fn open(&mut self, _: &str) -> std::result::Result<(),String> { panic!() }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> std::result::Result<(),String> { panic!() }
        fn instance(&self) -> std::result::Result<Option<Identity>,String> { Ok(Some(Identity::default())) }
        fn moved_on(&self) -> bool { self.mode == "changed" && self.captured }
        fn pictured(&mut self) -> bool { true }
        fn read(&mut self) -> std::result::Result<Vec<Node>,String> {
            assert_ne!(self.mode,"excluded");
            if self.mode == "private_badge" {
                let mut badge = Node::new("1","status","Private Browsing","");
                badge.toolbar = true;
                return Ok(vec![badge]);
            }
            let role = if self.mode == "secret" || self.mode == "late" && self.captured { "password" } else { "button" };
            Ok(vec![Node::new("1",role,"Field","")])
        }
        fn truncation(&self) -> Truncation { Truncation { truncated:self.mode == "cut", ..Default::default() } }
        fn capture_rgb(&mut self) -> std::result::Result<(Rgb,[f64;4]),String> {
            assert!(!matches!(self.mode,"cut"|"secret"|"excluded"|"private_badge"|"private_title"|"private_url"));
            self.captured = true;
            Ok((Rgb {w:16,h:16,px:vec![128;768]},[0.,0.,16.,16.]))
        }
    }
    for mode in ["secret","late","changed","cut","excluded","private_badge","private_title","private_url","safe"] {
        let rules = crate::keep_out::Rules::parse(if mode == "excluded" { "Paper" } else { "" });
        let mut desk = crate::keep_out::guarded(Box::new(Window{mode,captured:false}), &rules);
        assert_eq!(preview(&mut desk).is_some(),mode == "safe","{mode}");
    }
}

#[test]
fn link_reconnect_polls_the_same_task_without_restarting() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let dir = tempfile::tempdir_in(root).unwrap();
    let path = dir.path().join("host.db");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let ep = Endpoint::direct(listener.local_addr().unwrap()).unwrap();
    let desk = Identity::new("Desk").unwrap();
    let phone = Identity::new("Pocket").unwrap();
    let mut vault = Vault::new(&desk).unwrap();
    vault.add(&desk,phone.member()).unwrap();
    let replica = Replica::new(desk.clone(),vault).unwrap();
    Local::create(&path,replica,ep.clone()).unwrap().allow_tasks(phone.member().sign,true).unwrap();
    let (tx,rx) = mpsc::channel();
    let state = Arc::new(Mutex::new(None));
    let serve = handler(path,state.clone(),move |v| tx.send(v).unwrap());
    let server = ep.clone();
    let invite = relay::room().unwrap();
    let expected = phone.member();
    let job = std::thread::spawn(move || {
        for _ in 0..3 {
            let ch = server.accept_invite(&listener,&desk,invite,|m,_| *m == expected).unwrap();
            let _ = serve(ch);
        }
    });
    let connect = || ep.channel(&phone,invite,false,None,|_,_| true).unwrap();
    let mut ch = connect();
    let id = read(&mut ch).unwrap()["ticket"].clone();
    send(&mut ch,json!({"id":id,"start":"Open a draft"})).unwrap();
    assert_eq!(read(&mut ch).unwrap()["step"],"Starting…");
    assert_eq!(rx.recv().unwrap()["start"],"Open a draft");
    drop(ch);
    state.lock().unwrap().as_mut().unwrap().update(&json!({"id":id,"confirm":{"n":7,"question":"Delete this draft?","about":"Draft"}}));
    let mut ch = connect();
    assert_ne!(read(&mut ch).unwrap()["ticket"],id);
    send(&mut ch,json!({"id":id})).unwrap();
    assert_eq!(read(&mut ch).unwrap()["confirm"]["n"],7);
    send(&mut ch,json!({"id":id,"line":"stop"})).unwrap();
    assert_eq!(read(&mut ch).unwrap()["done"],"Stopped.");
    assert_eq!(rx.recv().unwrap()["stop"],true);
    let mut ch = connect();
    read(&mut ch).unwrap();
    send(&mut ch,json!({"id":id,"start":"Open a draft"})).unwrap();
    assert!(read(&mut ch).is_err());
    job.join().unwrap();
    assert!(rx.try_recv().is_err());
}

#[test]
fn link_revoked_device_cannot_poll_status_and_private_task_stays_hidden() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let dir = tempfile::tempdir_in(root).unwrap();
    let path = dir.path().join("host.db");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let ep = Endpoint::direct(listener.local_addr().unwrap()).unwrap();
    let desk = Identity::new("Desk").unwrap();
    let phone = Identity::new("Pocket").unwrap();
    let mut vault = Vault::new(&desk).unwrap();
    vault.add(&desk, phone.member()).unwrap();
    Local::create(&path, Replica::new(desk.clone(), vault).unwrap(), ep.clone()).unwrap()
        .allow_tasks(phone.member().sign, true).unwrap();
    let state = Arc::new(Mutex::new(None));
    let serve = handler(path.clone(), state.clone(), |_| {});
    let server = ep.clone();
    let invite = relay::room().unwrap();
    let expected = phone.member();
    let job = std::thread::spawn(move || {
        let ch = server.accept_invite(&listener, &desk, invite, |m, _| *m == expected).unwrap();
        let _ = serve(ch);
    });
    let mut ch = ep.channel(&phone, invite, false, None, |_, _| true).unwrap();
    let id = read(&mut ch).unwrap()["ticket"].clone();
    send(&mut ch, json!({"id": id, "start": "Check the weather"})).unwrap();
    assert_eq!(read(&mut ch).unwrap()["step"], "Starting…");
    // Revoke tasks mid-run: even an empty status poll must be rejected immediately.
    Local::load(&path).unwrap().allow_tasks(phone.member().sign, false).unwrap();
    state.lock().unwrap().as_mut().unwrap().update(&json!({"id": id, "step": "Reading private mail"}));
    send(&mut ch, json!({"id": id})).unwrap();
    assert!(read(&mut ch).is_err());
    job.join().unwrap();
    // Once a task enters a private window, subsequent steps and results stay hidden.
    let mut task = Task { id: "p".into(), owner: phone.member(), question: None, last: 0, sensitive: false, status: Value::Null };
    task.update(&json!({"id": "p", "step": "Opened Private Browsing"}));
    assert_eq!(task.status["step"], "Working…");
    task.update(&json!({"id": "p", "step": "Reading account balance"}));
    assert_eq!(task.status["step"], "Working…");
    task.update(&json!({"id": "p", "done": "Balance is 500"}));
    assert_eq!(task.status["done"], "Check the result on the computer.");
}
