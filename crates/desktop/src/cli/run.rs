use crate::{agent, cli::desktop, providers, net::navigation, platform, engine::session::{self, Session}, ui::show, mcp};
use std::{
    io::{self, BufRead, Read},
    process::Command,
    sync::{atomic::Ordering::SeqCst, Arc},
    thread,
};

#[path = "mini.rs"]
mod mini;

/// The bar says that macOS does not let Openfall act in apps yet. What needs no more than an answer, a reminder
/// or an app that opens is done all the same; for the rest the bar asks for that permission, and goes on then.
const NO_ACCESS: &str = "Enable Accessibility for desktop control.";

/// One request from the command bar. Started when the person begins typing,
/// so the app they were in is captured and the agent connection is warm by
/// the time they press Return.
pub(crate) fn request(provider: String, model: String, demo: bool, mut mode: session::Mode) -> Result<(), String> {
    use session::Gate;
    let gate = Arc::new(mcp::Control::default());
    if !demo { thread::spawn(crate::engine::acting_lock::sweep_balances); }
    // The bar that started this asks the person itself, and hears what they say to it.
    gate.in_words.store(std::env::var("OPENFALL_ASKS").is_ok_and(|v| v == "voice"), SeqCst);
    let mut session = Session::new(desktop(demo), demo);
    let _privacy = agent::Privacy::enter(&session.private, false);
    session.mode = mode;
    session.needs_access = std::env::var_os("OPENFALL_NEEDS_ACCESS").is_some();
    session.ticket = std::env::var_os("OPENFALL_CLAIM").map(Into::into);
    session.yield_to_user = !demo && mode == session::Mode::Run;
    session.auto = gate.auto.clone();
    // Capture the app the person is working in before anything else changes focus.
    if !session.needs_access { let _ = session.attach(None, gate.as_ref()); }

    // Windows takes half a second to name its apps: while the person still writes.
    #[cfg(windows)]
    if !demo { thread::spawn(crate::platform::know_apps); }

    // Warm the provider in parallel with typing.
    let connect = || (provider != "local").then(|| {
        let (p, m, g) = (provider.clone(), model.clone(), gate.clone());
        thread::spawn(move || providers::connect(&p, &m, agent::SYSTEM, g.as_ref()))
    });
    let mut warm = connect();

    // A warm process nobody uses exits on its own.
    let got = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let idle = got.clone();
    thread::spawn(move || {
        thread::sleep(std::time::Duration::from_secs(150));
        if !idle.load(SeqCst) {
            std::process::exit(0);
        }
    });
    // While the person speaks, the bar sends what was heard so far. Clauses that are
    // already certain (open an app or a site, followed by more words) start now.
    let mut early: Vec<agent::early::Certain> = vec![];
    let mut early_hear = agent::early_arrange::EarlyHear::new(
        (provider != "local").then(|| -> agent::early_arrange::Connector {
            let (p, m) = (provider.clone(), model.clone());
            Box::new(move |g| providers::brief(&p, &m, agent::early_arrange::EarlyHear::SYSTEM, g).ok())
        }),
        gate.clone(),
    );
    // The question this request answers, with the request it was about.
    let mut open_question: Option<(String, String)> = None;
    let mut heard = false;
    // It was asked some time ago, and there.
    let mut arrival = None;
    let mut place: Option<agent::later::Place> = None;
    // The request was spoken: other ways it was written down.
    let mut also: Option<Vec<String>> = None;
    let mut bg_requested = matches!(std::env::var("OPENFALL_BACKGROUND").as_deref(), Ok("1" | "on" | "true"));
    let mut loaded = false;
    let mut pool = String::new();
    let mut previous = String::new();
    let mut early_live = mode == session::Mode::Run && !session.needs_access;
    let mut shown = false;
    // This process may have waited since before a shortcut was made: read when they begin to speak.
    #[cfg(target_os = "android")]
    if !demo && std::env::var_os("OPENFALL_SOCKET").is_some() {
        session.starts = agent::later::Starts::On;
        session.watch_enabled = true;
    }
    let mut late = None;
    let mut remembered = demo;
    let mut input = io::stdin().lock();
    let text = loop {
        let mut line = String::new();
        if input.by_ref().take(8192).read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            return Err("Enter a request.".into());
        }
        // Said to one that only waits as well: that is no use of it.
        if switched(&gate, &line) { continue; }
        if let Some(data) = line.trim_end().strip_prefix("\u{1}part ") {
            if !platform::from_the_bar() { return Err("Invalid task.".into()); }
            (pool, session.division.data, session.division.scope) = serde_json::from_str(data).map_err(|_| "Invalid part")?;
            session.division.worker = true;
            session.can_enable_starts = false;
            early_live = false;
            early_hear.stop();
            continue;
        }
        if line.trim_end() == "\u{1}divide" && platform::from_the_bar() { session.division.allowed = true; continue; }
        if let Some(data) = line.trim_end().strip_prefix("\u{1}fired ") {
            if !platform::from_the_bar() || demo || mode != session::Mode::Run { return Err("Only the bar can deliver a file event.".into()); }
            arrival = Some(serde_json::from_str::<[String; 3]>(data).map_err(|_| "Invalid file event")?);
            session.starts = agent::later::Starts::Fired;
            session.can_enable_starts = false;
            early_live = false;
            early_hear.stop();
            continue;
        }
        if let Some(question) = line.trim_end().strip_prefix("\u{1}phone-late ") {
            if cfg!(target_os = "android") && !demo && session.starts.fired() { late = Some(question.to_owned()); }
            continue;
        }
        match line.trim_end() {
            "\u{1}starts" if !demo && !session.starts.fired() && platform::from_the_bar() => { session.starts = agent::later::Starts::On; continue; }
            "\u{1}starts-ask" if !demo && !session.starts.fired() && platform::from_the_bar() => { session.can_enable_starts = true; continue; }
            "\u{1}watch" if !demo && platform::from_the_bar() => { session.watch_enabled = true; continue; }
            "\u{1}fired" => { session.starts = agent::later::Starts::Fired; session.can_enable_starts = false; early_live = false; early_hear.stop(); continue; }
            "\u{1}background" => { bg_requested = true; early_live = false; early_hear.stop(); continue; }
            _ => {}
        }
        got.store(true, SeqCst);
        if let Some(data) = line.strip_prefix("\u{1}edit ") {
            if !demo && platform::from_the_bar() && mode == session::Mode::Run {
                session.last_text_edit = session::LastTextEdit::unpack(data);
            }
            continue;
        }
        if let Some(apps) = line.strip_prefix("\u{1}seen ") {
            session.recent_apps = apps.chars().filter(|c| !c.is_control()).take(200).collect();
            continue;
        }
        if let Some(v) = line.strip_prefix("\u{1}asked ").and_then(|j| serde_json::from_str::<serde_json::Value>(j).ok()) {
            if let (Some(t), Some(q)) = (v["task"].as_str(), v["question"].as_str()) { open_question = Some((t.into(), q.into())); }
            continue;
        }
        if let Some(ago) = agent::hearing::in_doubt(&line) { (heard, session.since_last) = (true, ago); continue; }
        if let Some(there) = line.strip_prefix("\u{1}place ") { place = serde_json::from_str(there).ok(); continue; }
        if let Some(other) = line.strip_prefix("\u{1}also ") { also = Some(agent::hearing::others(other)); continue; }
        if !line.starts_with('\u{1}') { received(); }
        if !demo && (!remembered || !line.starts_with('\u{1}')) && &crate::keep_out::current() != crate::keep_out::rules() {
            return Err("The keep-out list changed. Please try again.".into());
        }
        if early.is_empty() && !session.needs_access { session.join(gate.as_ref()); }
        if !remembered {
            if !session.private_task && !session.private_place() { crate::link::sync_soon(); }
            session.memory = agent::memory::Memory::load();
            session.instructions = agent::instructions::load();
            if !demo && platform::from_the_bar() && mode == session::Mode::Run && !session.starts.fired() {
                let bar_mode = crate::cli::memory::load_bar_mode();
                if bar_mode != session::Mode::Run {
                    mode = bar_mode;
                    session.mode = bar_mode;
                    session.yield_to_user = false;
                    early_live = false;
                    early_hear.stop();
                }
            }
            remembered = true;
        }
        // The voice says that this is all of it. It is thought about, and nothing is done yet.
        if let Some(all) = line.strip_prefix("\u{1}pause ") {
            let mut ways = all.trim().split('\u{1f}');
            let said = ways.next().unwrap_or_default().to_string();
            if said.is_empty() || !early_live || provider == "local" || needs_final(&said, session.starts.on()) || session.memory.shortcut_prefix(&said) { continue; }
            also = Some(ways.map(str::to_string).collect());
            *gate.speech.lock().unwrap() = mcp::Speech::start(&said, true);
            break said;
        }
        let begins = line.strip_prefix("\u{1}begin ");
        let Some(partial) = begins.or(line.strip_prefix("\u{1}early ")) else { break line.trim().to_owned() };
        if session.memory.shortcut_prefix(partial) { early_hear.stop(); continue; }
        // "After 5 hours open …": nothing of that is for now.
        early_live &= partial.trim().starts_with(&previous) && !agent::later::mentions(partial) && !needs_final(partial, session.starts.on());
        partial.trim().clone_into(&mut previous);
        if !early_live {
            early_hear.stop();
            continue;
        }
        if !loaded && !session.starts.fired() { session.history = agent::Conversation::load(demo); loaded = true; }
        session.user_request = partial.trim().to_string();
        let split = agent::early::split(partial.trim(), false, &session);
        if !split.done.starts_with(&early) {
            early_live = false; // The transcript was revised: leave the rest to the final request.
            early_hear.stop();
            continue;
        }
        for step in split.done[early.len()..].to_vec() {
            if matches!(step, agent::early::Certain::Site { .. }) && !agent::early::site_ready(partial, session.placed()) { break; }
            if !agent::early::early_ok(&step) {
                early_live = false;
                early_hear.stop();
                break;
            }
            let front = (early.is_empty() && matches!(step, agent::early::Certain::App(_)) && session.plain_to_see()).then(|| session.app_name());
            if !agent::early::first_destination(&early, &step, front.as_deref()) { break; }
            if !shown {
                session.show = show::Show::start();
                shown = true;
            }
            if early.is_empty() { session.begun = Some((std::time::SystemTime::now(), session.app_name())); }
            if run_certain(&mut session, gate.as_ref(), &step, false).is_err() {
                early_live = false;
                early_hear.stop();
                break;
            }
            early.push(step);
        }
        if early_live {
            let can_arrange = !demo && session.approve == session::Approve::Risky && !session.consent_per_app;
            let open = if can_arrange { session.open_apps() } else { vec![] };
            let front_arrange = (!session.app_name().is_empty()).then(|| session.app_name());
            let front_open = session.plain_to_see().then(|| session.app_name());
            let busy = session.person_busy();
            let ready = early_hear.hear(
                partial,
                &open,
                front_arrange.as_deref(),
                front_open.as_deref(),
                &session,
                &early,
                can_arrange,
                !split.done.is_empty(),
                busy,
            );
            for wp in ready.places {
                if !shown {
                    session.show = show::Show::start();
                    shown = true;
                }
                early_hear.place(&wp, &mut session, gate.as_ref());
            }
            if early.is_empty() {
                if let Some(step) = ready.open {
                    if !shown {
                        session.show = show::Show::start();
                        shown = true;
                    }
                    session.begun = Some((std::time::SystemTime::now(), session.app_name()));
                    if run_certain(&mut session, gate.as_ref(), &step, false).is_ok() {
                        early.push(step);
                    } else {
                        early_live = false;
                        early_hear.stop();
                    }
                }
            }
        }
        // More than that waits for a model, but not for the end of the sentence.
        if begins.is_some() && early_live && provider != "local" && !agent::early::place_words(partial) && early.len() == split.done.len() {
            let from = partial.rfind(&split.rest).unwrap_or(0);
            if let Some(n) = agent::early::leads(&split.rest, matches!(early.last(), Some(agent::early::Certain::Site { .. }))) {
                let said = partial[..from + n].trim().to_string();
                *gate.speech.lock().unwrap() = mcp::Speech::start(&said, false);
                also = Some(vec![]);
                agent::trace(std::time::Instant::now(), "begun before the sentence is over");
                break said;
            }
        }
    };
    drop(input);
    if !demo {
        session.memory = agent::memory::Memory::load();
        session.instructions = agent::instructions::load();
    }
    let link_settings = crate::link::words(&text);
    let linked = link_settings.is_some() || session.memory.wish(&text).is_some();
    let shortcut_allowed = !session.division.worker && mode == session::Mode::Run && !heard && !session.starts.fired() && open_question.is_none() && place.is_none() && early.is_empty();
    let workflow_cmd = !heard && !session.starts.fired() && open_question.is_none() && place.is_none() && early.is_empty() && agent::workflows::is_command(&text);
    let shortcut = (shortcut_allowed && !linked && !workflow_cmd).then(|| session.memory.match_shortcut(&text).cloned()).flatten();
    let shortcut_words = linked || workflow_cmd || shortcut_allowed && agent::memory::shortcut_command(&text);
    if shortcut.is_none() && !shortcut_words && early_live && !agent::later::mentions(&text) && !needs_final(&text, session.starts.on()) {
        let can_arrange = !demo && session.approve == session::Approve::Risky && !session.consent_per_app;
        let open = if can_arrange { session.open_apps() } else { vec![] };
        let front_arrange = (!session.app_name().is_empty()).then(|| session.app_name());
        let front_open = session.plain_to_see().then(|| session.app_name());
        let busy = session.person_busy();
        let ready = early_hear.finish(&text, &open, front_arrange.as_deref(), front_open.as_deref(), &early, can_arrange, busy);
        for wp in ready.places {
            if !shown {
                session.show = show::Show::start();
                shown = true;
            }
            early_hear.place(&wp, &mut session, gate.as_ref());
        }
        if early.is_empty() {
            if let Some(step) = ready.open {
                if !shown {
                    session.show = show::Show::start();
                    shown = true;
                }
                session.begun = Some((std::time::SystemTime::now(), session.app_name()));
                if run_certain(&mut session, gate.as_ref(), &step, false).is_ok() {
                    early.push(step);
                }
            }
        }
    } else {
        early_hear.stop();
    }
    let (keep_out,file_wish) = if shortcut.is_none() && !shortcut_words && !session.starts.fired() && !demo && !heard && mode == session::Mode::Run && place.is_none() && open_question.is_none() && early.is_empty() {
        let mut fw = platform::file_step::undo::wish(&text);
        if matches!(fw, Some(platform::file_step::undo::Wish::UndoMaybe)) {
            let has = session.last_text_edit.is_none() && session.history.change.is_none()
                && platform::folder_path("Home").is_some_and(|h| platform::file_step::undo::has_recent(&h));
            if !has { fw = None; }
        }
        (crate::keep_out::wish(&text), fw)
    } else { (None,None) };
    let job = (shortcut_allowed && shortcut.is_none() && !shortcut_words && !demo && keep_out.is_none() && file_wish.is_none())
        .then(|| agent::job::wish(&text, chrono::Local::now())
            // Said in the moment between two pieces, it means the job all the same.
            .or_else(|| (agent::words::is_stop(text.trim()) && agent::later::Later::load().job_next().is_some()).then_some(agent::job::Wish::Pause))).flatten();
    let mini_text = shortcut.as_ref().map_or(&text, |s| &s.target).clone();
    let mini_request = if shortcut_allowed && !shortcut_words && shortcut.as_ref().is_none_or(|s| s.workflow.is_none()) && !demo && !bg_requested
        && keep_out.is_none() && file_wish.is_none() && job.is_none()
        && std::env::var_os("OPENFALL_RESUME").is_none() {
        mini::request(&mini_text)?
    } else { None };
    let mut text = if shortcut.is_some() || shortcut_words { text } else { agent::early::tidy(&text, &session).to_string() };
    if text.is_empty() {
        return Err("Enter a request.".into());
    }
    // From here, closing stdin (Stop in the bar) cancels everything.
    let watcher = gate.clone();
    let private = session.private_flag();
    let of_job = job.is_some();
    let (mini_send, mini_replies) = match mini_request {
        Some(_) => {
            let (send, receive) = std::sync::mpsc::sync_channel(4);
            (Some(send), Some(receive))
        }
        None => (None, None),
    };
    thread::spawn(move || {
        let _privacy = agent::Privacy::share(private);
        let mut input = io::stdin().lock();
        loop {
            let mut line = String::new();
            // Only words the person adds keep it open; anything else ends the task.
            if !matches!(input.by_ref().take(8192).read_line(&mut line), Ok(1..)) { break; }
            match line.trim_end() {
                "\u{1}desk away" => { watcher.desk_away(true); continue }
                "\u{1}desk back" => { watcher.desk_away(false); continue }
                "\u{1}giveback" => {
                    watcher.set_paused(false);
                    if std::env::var_os("OPENFALL_BAR_STATUS").is_some() {
                        let id = std::env::var("OPENFALL_TASK").unwrap_or_else(|_| "bg".into());
                        eprintln!("\u{1}bg resumed {}", serde_json::json!({"id": id}));
                    }
                    continue;
                }
                // The bar tells a stop of the person apart from its own end: then the job waits for them.
                "\u{1}stop" => { if of_job { agent::job::stopped(); } break }
                _ => {}
            }
            if let Some(rest) = line.trim_end().strip_prefix("\u{1}takeover") {
                watcher.set_paused(true);
                let url = rest.trim();
                #[cfg(feature = "realtime")]
                if !url.is_empty()
                    && crate::browser::background::check_background_url(url, "", crate::keep_out::rules())
                        == crate::browser::background::UrlCheck::Allowed
                {
                    let _ = platform::open_url_os(url, None);
                }
                if std::env::var_os("OPENFALL_BAR_STATUS").is_some() {
                    let id = std::env::var("OPENFALL_TASK").unwrap_or_else(|_| "bg".into());
                    eprintln!("\u{1}bg paused {}", serde_json::json!({"id": id, "url": url}));
                }
                continue;
            }
            if let Some(typed) = line.trim_end().strip_prefix("\u{1}type ") {
                if !typed.is_empty() { watcher.said.lock().unwrap().push(typed.to_owned()); }
                continue;
            }
            if let Some(data) = line.trim_end().strip_prefix("\u{1}colour ") { show::colour(data); continue; }
            if switched(&watcher, &line) { continue; }
            if agent::words::is_stop(line.trim()) { if of_job { agent::job::stopped(); } break; }
            if watcher.deny_in_words(line.trim()) { continue; }
            // The sentence it was started on is still being said.
            if watcher.speech.lock().unwrap().on.is_some() {
                watcher.speech.lock().unwrap().heard = Some(std::time::Instant::now());
                if line.starts_with('\u{1}') { continue; }
                received();
                let more = watcher.speech.lock().unwrap().end(line.trim());
                if let Some(more) = more { watcher.said.lock().unwrap().push(more); }
                continue;
            }
            match line.trim_end() {
                "\u{1}hold" => { *watcher.hold.lock().unwrap() = Some(std::time::Instant::now()); continue }
                "\u{1}go" => { *watcher.hold.lock().unwrap() = None; continue }
                _ => {}
            }
            if let Some(send) = &mini_send {
                if let Some(result) = mini::reply(&line) { let _ = send.try_send(result); continue; }
            }
            if let Some(answer) = mcp::Answer::read(line.trim_end()) {
                (*watcher.answer.lock().unwrap(), *watcher.hold.lock().unwrap()) = (Some(answer), None);
                continue;
            }
            // Everything else about it comes in the same line: see `agent::hearing`.
            let Some(more) = agent::hearing::more(&line) else { break };
            if !more.is_empty() {
                // "What are you doing?" / "are you stuck?" is answered at once without disturbing the task.
                let plain = agent::hearing::perhaps(&more).unwrap_or(&more);
                if agent::words::is_stop(plain) { if of_job { agent::job::stopped(); } break; }
                if agent::hearing::perhaps(&more).is_none() {
                    if let Some(wish) = agent::job::wish(plain, chrono::Local::now()).filter(|w| !matches!(w, agent::job::Wish::New { .. } | agent::job::Wish::Go)) {
                        if let Ok(Some(reply)) = agent::job::told(&wish, chrono::Local::now()) { show::say_now(&reply); }
                        if of_job && matches!(wish, agent::job::Wish::Pause | agent::job::Wish::End) { break; }
                        *watcher.hold.lock().unwrap() = None;
                        continue;
                    }
                }
                if watcher.deny_in_words(plain) { continue; }
                if agent::hearing::perhaps(&more).is_none() {
                    if let Some(reply) = watcher.pause_in_words(plain) {
                        show::say_now(reply);
                        *watcher.hold.lock().unwrap() = None;
                        continue;
                    }
                }
                if let Some(reply) = show::answer_status(plain) {
                    show::say_now(&reply);
                    *watcher.hold.lock().unwrap() = None;
                    continue;
                }
                watcher.said.lock().unwrap().push(more);
            }
            *watcher.hold.lock().unwrap() = None;
        }
        watcher.closed.store(true, SeqCst);
    });
    // Only the final, direct request can share. Keep the reply out of model history.
    if linked {
        gate.hear_out()?;
        gate.check()?;
        if !shortcut_allowed || !direct_request(heard,&gate) || demo || session.private_task || session.private_place() || crate::engine::acting_lock::shared() {
            return Err("Linked memory needs a direct, non-private request.".into());
        }
        session.claim()?;
        if let Some(pair) = link_settings {
            let words = if pair { "Open Linked devices to pair once with the code on both devices." }
                else { "Open Linked devices and choose the device to remove." };
            eprintln!("\u{1}linked-devices");
            println!("{words}");
        } else if let Some(wish) = session.memory.wish(&text) {
            println!("{}", session.memory.linked(wish));
        }
        return Ok(());
    }
    if let Some(request) = mini_request {
        gate.hear_out()?;
        gate.check()?;
        if !direct_request(heard, &gate) { return Err("The request changed.".into()); }
        if !platform::from_the_bar() {
            return Err(if cfg!(target_os = "macos") {
                "Openfall’s Mac bar is needed for a mini-app window."
            } else {
                "Openfall’s bar is needed for a mini-app window."
            }.into());
        }
        // Nothing on the screen is needed for it, so other tasks go on meanwhile.
        let mini_gate = mini::MiniGate(gate.as_ref());
        let found = match request.to_find() {
            Some(what) => {
                let (text, sites) = session.research(what, &mini_gate)?;
                mini_gate.check()?;
                session.show.status("Making the app");
                Some(mini::Found { text, sites })
            }
            None => None,
        };
        mini_gate.check()?;
        session.claim()?;
        let _privacy = agent::Privacy::enter(&session.private, true);
        let message = mini::run(request, &mini_text, found.as_ref(), &provider, &model, gate.as_ref(), &mini_replies.unwrap(), session.approve == session::Approve::All)?;
        println!("{message}");
        return Ok(());
    }
    if keep_out.is_some() || file_wish.is_some() {
        use session::Gate;
        if std::env::var_os("OPENFALL_BAR_STATUS").is_some() {
            eprintln!("\u{1}{}", if keep_out.is_some() { "keep-out" } else { "undo" });
        }
        gate.hear_out()?;
        gate.check()?;
        if direct_request(heard,&gate) {
            session.claim()?;
            if let Some(name) = keep_out {
                crate::keep_out::save(&name)?;
                println!("Added to your keep-out list.");
                return Ok(());
            }
            let wish = file_wish.unwrap();
            let home = platform::folder_path("Home").ok_or("There is no home folder")?;
            let check = || {
                let list = crate::keep_out::rules();
                if list.active() { list.check_undo(&session.app_name(), platform::front_app)?; }
                Ok(())
            };
            let message = wish.run(&home,gate.as_ref(),check)?;
            println!("{message}");
            return Ok(());
        }
    }
    let mut goes_on = false;
    if let Some(wish) = &job {
        use session::Gate;
        gate.hear_out()?;
        gate.check()?;
        if direct_request(heard, &gate) {
            if matches!(wish, agent::job::Wish::New { .. } | agent::job::Wish::Add(_)) && session.private_place() {
                return Err("Private work cannot become a job.".into());
            }
            if matches!(wish, agent::job::Wish::New { .. } | agent::job::Wish::Go) && provider == "local" {
                return Err("Choose an AI in the settings for a job.".into());
            }
            session.claim()?;
            if let Some(message) = agent::job::told(wish, chrono::Local::now())? {
                println!("{message}");
                return Ok(());
            }
            goes_on = true;
        }
    }
    if !shown {
        session.show = show::Show::start();
    }
    if goes_on {
        #[cfg(target_os = "android")]
        eprintln!("\u{1}job");
        if let Some(agent::job::Wish::New { until, .. }) = &job {
            show::say_now(&format!("On it{} 💪 Say “stop the job” any time.", until.map(|u| format!(" until {}", agent::later::moment(u).format("%H:%M"))).unwrap_or_default()));
        }
        agent::diary::begin(&session, session.memory.off, &format!("job · {provider} {model}"), &text, false);
        let plan = || providers::brief(&provider, &model, agent::job::SYSTEM, gate.as_ref());
        let outcome = agent::job::work(&mut session, gate.as_ref(), plan, || joined(warm.take()));
        agent::diary::end(&outcome, session.private_answer);
        let outcome = outcome.map_err(|e| agent::telling::plain_error(&e))?;
        if let Some(note) = providers::limit::notice() { println!("{note}"); }
        println!("{}", outcome.message);
        return Ok(());
    }
    if let Ok(name) = std::env::var("OPENFALL_RESUME") {
        if demo || mode != session::Mode::Run || session.starts.fired() { return Err("Resume unavailable.".into()); }
        let result = agent::checkpoint::resume(&mut session, gate.as_ref(), &name)?;
        println!("{result}");
        return Ok(());
    }
    session.show.status("Thinking");
    #[cfg(feature = "realtime")]
    if !bg_requested && crate::browser::background::is_background_request(shortcut.as_ref().map_or(text.as_str(), |s| &s.target)) {
        bg_requested = true;
    }
    if session.division.worker {
        session.division.public = agent::parts::public_read(&text) && open_question.is_none()
            && session.division.data.is_empty() && session.division.scope.is_empty() && !platform::names_browser(&text);
        bg_requested &= session.division.public;
    }
    if bg_requested && !demo && mode == session::Mode::Run {
        session.enable_background(&text);
        if std::env::var_os("OPENFALL_BAR_STATUS").is_some() {
            let id = if session.card_id.is_empty() { "bg" } else { session.card_id.as_str() };
            let mut title = crate::ui::tasks::label(id, &text);
            // "Open" alone says little: the place belongs to it.
            if !title.contains(' ') && title != "Private task" {
                let place = text.split_whitespace().nth(1).map(|w| w.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www."));
                if let Some(site) = place.and_then(|w| w.split('/').next()).filter(|s| s.contains('.')) { title = format!("{title} {}", site.trim_end_matches(['.', ','])).chars().take(32).collect(); }
            }
            eprintln!("\u{1}bg start {}", serde_json::json!({"id": id, "title": title, "step": "Starting…"}));
        }
    }
    if !loaded && !session.starts.fired() && !session.background { session.history = agent::Conversation::load(demo); }
    session.spoken = also.is_some();
    session.from_bar = !demo && !session.starts.fired() && !session.division.worker && platform::from_the_bar();
    if !demo && !session.starts.fired() && (session.starts.on() || session.direct_bar()) { session.later = agent::later::Later::unopened(); }
    session.hearings = also.unwrap_or_default();
    // A question about something else is no answer to it.
    if agent::guard::asks(&text) && agent::guard::of_the_world(&text) { open_question = None; }
    let how = format!("{} · {provider} {model}", if session.starts.fired() { "automatic" } else if place.is_some() { "timed" } else if heard { "heard" } else if session.spoken { "spoken" } else { "typed" });
    agent::diary::begin(&session, session.memory.off, how.trim_end(), &text, heard && open_question.is_none());
    if let Some((task, question)) = &open_question { agent::diary::add(&format!("answers “{question}”, asked about “{task}”")); }
    for step in &early { agent::diary::add(&format!("begun while they spoke: {}", step.describe())); }
    session.keep_progress = !demo && mode == session::Mode::Run && !session.starts.fired() && !heard && !shortcut_words && shortcut.as_ref().is_none_or(|s| s.workflow.is_none());
    let mut shortcut = shortcut;
    let outcome = loop {
        let shortcut = shortcut.take();
        let shortcut_words = shortcut_allowed && agent::memory::shortcut_command(&text);
        let said = text.clone();
        session.user_request = text.clone();
        let showing = session.show_only() || session.coaching();
        if shortcut.is_none() && !shortcut_words && !session.starts.fired() && open_question.is_none() && early.is_empty() && !showing { put_right(&mut session, &mut text); }
        if said != text { agent::diary::add(&format!("put right: {text}")); }
        let there = place.take().filter(|_| !showing && !agent::guard::show_only(&text));
        if there.is_some() { session.claim()?; }
        let request = shortcut.as_ref().map_or(text.as_str(), |s| s.target.as_str());
        let mut outcome = agent::with_history(&mut session, request, |s| {
            providers::limit::join_pool(pool.clone())?;
            if !s.private_task && !s.private_place() {
                if shortcut_words {
                    gate.settle()?;
                    if let Some(message) = s.memory.shortcut_command_with_ticket(&text, &mut s.ticket)? {
                        s.private_answer = true;
                        #[cfg(target_os = "android")]
                        if std::env::var_os("OPENFALL_BAR_STATUS").is_some() { eprintln!("\u{1}shortcuts-changed"); }
                        s.finish(&message);
                        return Ok(agent::Outcome { message, ok: true });
                    }
                }
                if let Some(shortcut) = shortcut.as_ref() {
                    gate.settle()?;
                    if gate.waiting() { return Err("The request changed.".into()); }
                    s.user_request = request.to_string();
                    s.hearings.clear();
                    if let Some(name) = &shortcut.workflow {
                        let outcome = crate::cli::workflow::run_saved(s, gate.as_ref(), name, &[])?;
                        s.finish(&outcome.message);
                        return Ok(outcome);
                    }
                }
            } else if shortcut.is_some() {
                return Err("Shortcut unavailable in private work.".into());
            }
            if workflow_cmd {
                gate.settle()?;
                if gate.waiting() { return Err("The request changed.".into()); }
                if let Some((name, wf_args)) = agent::workflows::parse_run(request) {
                    let outcome = crate::cli::workflow::run_from_text(s, gate.as_ref(), &name, &wf_args)?;
                    s.finish(&outcome.message);
                    return Ok(outcome);
                }
                if let Some((name, wf_req)) = agent::workflows::parse_save(request) {
                    let outcome = crate::cli::workflow::save_from_text(s, gate.as_ref(), &name, &wf_req, warm.take(), &provider, &model)?;
                    s.finish(&outcome.message);
                    return Ok(outcome);
                }
            }
            if let Some(question) = late.take() { gate.confirm(&question, request, &question)?; }
            if let Some(file) = arrival.take() {
                return agent::later::arrival(s, gate.as_ref(), file, &text);
            }
            let mut request = request;
            let original = request;
            if !early_hear.placed().is_empty() && early.is_empty() && open_question.is_none() && shortcut.is_none() && !showing {
                let open = s.open_apps();
                let front = (!s.app_name().is_empty()).then(|| s.app_name());
                request = early_hear.remaining(request, &open, front.as_deref());
                if request.is_empty() {
                    s.finish("Window placed.");
                    return Ok(agent::Outcome { message: "Window placed.".into(), ok: true });
                }
            }
            if let Some(place) = there { s.user_request = text.clone(); agent::later::go_back(s, gate.as_ref(), place)?; }
            if !demo && !showing && !heard && mode == session::Mode::Run && !s.starts.fired() && !s.private_task && !s.private_place()
                && !s.background && (early_hear.placed().is_empty() || original!=request) && open_question.is_none() && shortcut.is_none()
                && !shortcut_words && !s.needs_access && (s.deeds == 0 && s.steps == 0 || !early.is_empty() || !early_hear.placed().is_empty()) && !gate.talking() && !gate.waiting() {
                if !s.hearings.iter().any(|h| crate::engine::stakes::asks_first(h))
                    && !s.history.still_meant(request).is_some_and(crate::engine::stakes::asks_first) {
                    s.division.prepare(request);
                    if !early.is_empty() || !early_hear.placed().is_empty() {
                        agent::parts::keep_first(s,&early,!early_hear.placed().is_empty());
                    }
                }
                if s.division.ready.is_some() {
                    let result = agent::parts::dispatch(s,gate.as_ref())?;
                    let Some(first) = s.division.first.take() else { return Ok(result) };
                    if first.is_empty() { return Ok(result); }
                    return route(s,gate.as_ref(),&first,warm.take(),&provider,&[],None,false);
                }
                if s.division.continuing && provider!="local" {
                    let mut model = joined(warm.take())?;
                    let prompt = if early.is_empty() { request.to_owned() } else {
                        agent::early::remaining(&agent::early::Split { done:early.clone(), rest:request.into() })
                    };
                    return agent::plan(s,gate.as_ref(),&prompt,model.as_mut(),&mut Default::default());
                }
            }
            route(s, gate.as_ref(), request, warm.take(), &provider, &early, open_question.as_ref(), heard)
        }).or_else(|e| declined(&mut session, e));
        if let Err(e) = gate.hear_out() { if outcome.is_ok() { outcome = Err(e); } }
        // It was another sentence, or it went on after what it was started on was done.
        let changed = gate.speech.lock().unwrap().changed.take();
        let more = changed.or_else(|| {
            use session::Gate;
            let mine = |all: Vec<String>| all.into_iter().filter(|m| agent::hearing::perhaps(m).is_none()).collect::<Vec<_>>().join(" ");
            (outcome.is_ok() && gate.speech.lock().unwrap().own > 0).then(|| mine(gate.added())).filter(|m| !m.is_empty())
        });
        if session.starts.fired() { session.drop_large_buffers(); break outcome; }
        let Some(more) = more else { session.drop_large_buffers(); break outcome };
        agent::diary::add(&format!("it went on: {more}"));
        text = more;
        early.clear();
        early_hear = agent::early_arrange::EarlyHear::new(None, gate.clone());
        session.hearings.clear();
        session.ahead = None;
        warm = connect();
    };
    let disabled = outcome.as_ref().is_ok_and(|o| o.message == agent::later::OFF || o.message == agent::later::LEFT_OFF);
    agent::diary::end(&outcome, disabled || session.overheard || session.private_answer);
    if !disabled && !session.overheard && !session.starts.fired() && !session.background && session.history.save(demo).is_err() { eprintln!("Could not update conversation history."); }
    match outcome {
        Ok(o) => {
            if session.background && std::env::var_os("OPENFALL_BAR_STATUS").is_some() {
                let id = if session.card_id.is_empty() { "bg" } else { session.card_id.as_str() };
                #[cfg(feature = "realtime")]
                let sources: Vec<String> = session.sources.list().to_vec();
                #[cfg(not(feature = "realtime"))]
                let sources: Vec<String> = vec![];
                eprintln!("\u{1}bg done {}", serde_json::json!({
                    "id": id,
                    "ok": o.ok,
                    "answer": o.message,
                    "sources": sources,
                }));
            }
            if o.ok && !demo && !session.private_task && !session.starts.fired() {
                if let Some(data) = session.last_text_edit.as_ref().and_then(session::LastTextEdit::pack).filter(|_| platform::from_the_bar()) {
                    eprintln!("\u{1}edit {data}");
                }
            }
            session.close_background();
            if session.tick { show::tick(); }
            if session.overheard { show::nothing(); }
            if let Some(note) = providers::limit::notice() { println!("{note}"); }
            println!("{}", o.message);
            if o.ok && !session.division.worker { beside::finish(&mut session, gate, provider, model, &o.message); }
            if !o.ok {
                std::process::exit(2)
            }
            Ok(())
        }
        Err(e) => {
            // The bar shows where to set that right, and asks once more by itself if nothing was done yet.
            #[cfg(not(target_os = "android"))]
            if std::env::var_os("OPENFALL_BAR_STATUS").is_some() && !session.starts.fired() && !session.division.worker && providers::failure::told(&e).is_some_and(|(fix, _)| fix) {
                eprintln!("\u{1}needs-ai{}", if session.steps == 0 && session.deeds == 0 { " again" } else { "" });
            }
            let e = agent::telling::plain_error(&e);
            if session.background && std::env::var_os("OPENFALL_BAR_STATUS").is_some() {
                let id = if session.card_id.is_empty() { "bg" } else { session.card_id.as_str() };
                #[cfg(feature = "realtime")]
                let sources: Vec<String> = session.sources.list().to_vec();
                #[cfg(not(feature = "realtime"))]
                let sources: Vec<String> = vec![];
                eprintln!("\u{1}bg done {}", serde_json::json!({
                    "id": id,
                    "ok": false,
                    "answer": e,
                    "sources": sources,
                }));
            }
            session.close_background();
            session.show.end(&format!("Stopped: {e}"));
            if e == NO_ACCESS { eprintln!("{e}"); std::process::exit(77); }
            Err(e)
        }
    }
}

/// The person switched auto mode, now or before this task. That is theirs alone, so it is taken from the bar
/// of this very program and from nobody else: an agent that starts this cannot free itself of the questions.
fn switched(gate: &mcp::Control, line: &str) -> bool {
    let on = match line.trim_end() { "\u{1}auto on" => true, "\u{1}auto off" => false, _ => return false };
    let allowed = on && platform::from_the_bar();
    if on && !allowed { eprintln!("Auto mode can only be switched on in Openfall itself."); }
    gate.auto.store(allowed, SeqCst);
    true
}

/// "Akta, not actor": that is the request before it once more, with the word put right that was misheard.
pub(crate) fn put_right(session: &mut Session, text: &mut String) {
    if session.last_text_edit.is_some() && agent::shortcuts::follows_edit(text) { return; }
    // What was kept of it may be cut short, or have something left out.
    let Some(before) = session.history.last_request().filter(|b| b.chars().count() < 240 && !b.contains('[')).map(str::to_string) else { return };
    let Some(right) = agent::hearing::corrected(text, &before) else { return };
    session.hearings = session.hearings.iter().filter_map(|h| agent::hearing::corrected(h, &before)).filter(|h| *h != right && *h != before).collect();
    session.corrects = Some(std::mem::replace(text, right));
}

/// "Open chess", and it opened; but then came "dot com". What was begun while they were speaking and is
/// not what they said goes again, before the right thing comes.
fn put_back(session: &mut Session, gate: &dyn session::Gate, text: &str, wrong: &[agent::early::Certain], done: &[agent::early::Certain], kept: usize) -> session::Result<()> {
    use agent::early::Certain;
    let Some((since, was)) = session.begun.take() else { return Ok(()) };
    let site = session.placed() || done.iter().any(|c| matches!(c, Certain::Site { .. }));
    let mut gone = false;
    for step in wrong.iter().rev().filter(|s| !agent::early::still(text, s) || site && matches!(s, Certain::Site { .. })) {
        gate.check()?;
        let went = session.unopen(step, since);
        if !went && session.placed() && matches!(step, Certain::Site { .. }) {
            return Err("I couldn't identify the tab opened earlier, so I left it alone.".into());
        }
        agent::diary::add(&format!("{}: {}", if went { "taken back" } else { "not what they said, but it stays" }, step.describe()));
        gone |= went;
    }
    // The next step opens something by itself. Without one, back to where they were.
    let to = match done.get(kept.wrapping_sub(1)) { Some(Certain::App(a)) => a.clone(), Some(_) => String::new(), None => was };
    if gone && done.len() <= kept && !to.is_empty() {
        gate.sleep(std::time::Duration::from_millis(150))?;
        if let Err(e) = session.run(&session::Step::Open { app: to }, gate) { if agent::over(&e) { return Err(e); } }
    }
    Ok(())
}

/// They said no to a step, or nothing: the request ends there, in a friendly way. What they say next
/// can go on with it.
fn declined(session: &mut Session, why: String) -> session::Result<agent::Outcome> {
    let message = match why.strip_prefix("Denied: ").or_else(|| session.starts.fired().then_some(why.as_str())) {
        Some(mcp::SILENT) if session.starts.fired() => "No answer came, so I left that step out.",
        Some(mcp::NO) => "Okay, I left that out 👍",
        Some(mcp::SILENT) => "I got no answer, so I left that out. Say “continue” when you want me to go on.",
        _ => return Err(why),
    };
    session.finish(message);
    Ok(agent::Outcome { message: message.into(), ok: true })
}

#[path = "beside.rs"]
pub(crate) mod beside;

#[path = "heard.rs"]
mod heard;

pub(crate) type Warm = Option<thread::JoinHandle<session::Result<Box<dyn providers::Model + Send>>>>;

pub(crate) fn route(session: &mut Session, gate: &dyn session::Gate, text: &str, mut warm: Warm, provider: &str, early: &[agent::early::Certain], open: Option<&(String, String)>, heard: bool) -> session::Result<agent::Outcome> {
    session.user_request = text.to_string();
    session.beside = None;
    session.private_answer = false;
    session.file_answer = false;
    session.doubted = heard && open.is_none();
    session.unconfirmed = session.doubted;
    let showing = session.show_only() || session.coaching();
    if session.needs_access && (showing || agent::point::possible_place(session)) { return Err(NO_ACCESS.into()); }
    if (!session.division.scope.is_empty() || !session.division.data.is_empty()) && open.is_none() {
        let mut model = joined(warm)?;
        return agent::plan(session, gate, text, model.as_mut(), &mut Default::default());
    }
    let mut ready = None;
    if showing || session.spoken && !session.needs_access {
        if let Some(done) = agent::point::try_show(session, gate, showing, |prompt, shot| {
            if ready.is_none() { ready = joined(warm.take()).ok(); }
            match ready.as_deref_mut() {
                Some(m) => agent::point::reply(m, gate, prompt, shot),
                None => Ok(String::new()),
            }
        })? { return Ok(done); }
    }
    // "open chrome", then "go to example.com": the second one still means Chrome.
    session.browser_named = platform::names_browser(text) || open.is_some_and(|(task, _)| platform::names_browser(task))
        || session.history.last_request().is_some_and(platform::names_browser);
    // Whether it was meant for Openfall at all is for the agent to say: until then nothing is done about it.
    // `hearing::taken` does what is left out here.
    let plain = !session.unconfirmed && !showing && open.is_none() && session.mode == session::Mode::Run;
    let native = !session.starts.fired() && plain && early.is_empty() && !session.demo && !session.consent_per_app && !gate.talking() && !gate.waiting();
    let mut conflict = false;
    let chosen = if native || plain && !session.hearings.is_empty() {
        match heard::choose(session, gate, text, native)? {
            heard::Choice::Done(message) => { session.file_answer = true; session.finish(&message); return Ok(agent::Outcome { message, ok: true }); }
            heard::Choice::Conflict => { conflict = true; None }
            heard::Choice::Use(said) => Some(said),
        }
    } else { None };
    let first = text;
    let text = chosen.as_deref().unwrap_or(text);
    let plainly = !session.unconfirmed && !showing && !conflict;
    let localized = plainly.then(|| agent::words::normalize(text)).flatten();
    let watch = plain && !conflict && !session.demo && early.is_empty();
    let bar = session.direct_bar();
    if watch && !session.starts.on() && !session.can_enable_automatic() && agent::later::disabled_watch_for(text, bar) {
        session.finish(agent::later::OFF);
        return Ok(agent::Outcome { message: agent::later::OFF.into(), ok: true });
    }
    if watch && (session.starts.on() || bar) && text.trim().trim_end_matches(['.', '?', '!']).eq_ignore_ascii_case("stop watching") && session.later.has_window_watch() {
        gate.settle()?;
        if gate.waiting() { return Err("The request changed.".into()); }
        if let Some(message) = agent::later::control(session, gate, text, |_| None)? {
            session.finish(&message);
            return Ok(agent::Outcome { message, ok: true });
        }
    }
    if plainly && !session.starts.fired() && session.mode == session::Mode::Run && !session.demo && agent::watch::voice::might_be_watch(text) {
        if let Some(cmd) = agent::watch::voice::parse_control(text) {
            if !session.watch_enabled {
                session.finish(agent::watch::OFF);
                return Ok(agent::Outcome { message: agent::watch::OFF.into(), ok: true });
            }
            let store = agent::watch::store::Store::default_store()?;
            let msg = match cmd {
                agent::watch::voice::Command::StartWatching => {
                    eprintln!("\u{1}watch-start");
                    "Watching. Do the task, then say “finish recording”.".into()
                }
                agent::watch::voice::Command::StopWatching => {
                    eprintln!("\u{1}watch-stop");
                    "Stopped watching.".into()
                }
                agent::watch::voice::Command::List => {
                    let names = store.list()?;
                    if names.is_empty() { "No saved routines yet.".into() } else { format!("Your routines: {}.", names.join(", ")) }
                }
                agent::watch::voice::Command::Rename { old, new } => {
                    let r = store.rename(&old, &new)?;
                    format!("Renamed routine to “{}”.", r.name)
                }
                agent::watch::voice::Command::Delete { name } => {
                    store.delete(&name)?;
                    format!("Deleted routine “{name}”.")
                }
                agent::watch::voice::Command::Run { .. } => unreachable!(),
            };
            session.finish(&msg);
            return Ok(agent::Outcome { message: msg, ok: true });
        }
    }
    if plainly && !session.starts.fired() && session.mode == session::Mode::Run && !session.demo && session.watch_enabled {
        if let Ok(store) = agent::watch::store::Store::default_store() {
            if let Some((routine, values)) = agent::watch::voice::match_run(text, &store)? {
                let mut model_opt = if provider != "local" {
                    if ready.is_none() { ready = joined(warm.take()).ok(); }
                    ready.take()
                } else {
                    None
                };
                let m = model_opt.as_mut().map(|m| m.as_mut() as &mut dyn providers::Model);
                let report = agent::watch::replay::run(session, gate, &routine, &values, m)?;
                return Ok(report.outcome);
            }
        }
    }
    if watch && (session.starts.on() || bar) && agent::later::event_words(text) {
        gate.settle()?;
        if gate.waiting() { return Err("The request changed.".into()); }
        if let Some(message) = agent::later::control(session, gate, text, |prompt| {
            if ready.is_none() { ready = joined(warm.take()).ok(); }
            ready.as_mut()?.turn(prompt, gate, &mut |_| true).ok().filter(|_| !gate.waiting() && gate.check().is_ok())
        })? {
            session.finish(&message);
            return Ok(agent::Outcome { message, ok: true });
        }
    }
    if native && !conflict {
        if let Some(fact) = platform::facts::asked(text) {
            let message = session.fact(fact, gate)?;
            session.finish("Answered locally.");
            return Ok(agent::Outcome { message, ok: true });
        }
    }
    if plainly && session.mode == session::Mode::Run {
        if agent::guard::listening_cue(text) {
            session.asking = true;
            session.show.end("I'm listening.");
            show::asks();
            return Ok(agent::Outcome { message: "I'm listening.".into(), ok: true });
        }
        if agent::guard::bare_continue(text) && open.is_none() && session.history.unfinished_task().is_none() && session.history.change.is_none() {
            let msg = "What would you like me to continue?";
            session.asking = true;
            session.show.end(msg);
            show::asks();
            return Ok(agent::Outcome { message: msg.into(), ok: true });
        }
    }
    session.memory.about = open.map_or(text, |(task, _)| task).to_string();
    if let Some((_, question)) = open { session.memory.answered(question, text); }
    // A question that has nothing to do with the screen: nobody has to look at it, and nothing opens.
    if plainly { if let Some(done) = agent::ask::known(session, gate, text, open).map_err(providers::redact::scrub)? { return Ok(done); } }
    if plainly && !session.starts.fired() && session.mode == session::Mode::Run && !session.demo {
        if open.is_none() && (early.is_empty() || platform::side_by_side(&text.trim().to_lowercase()).is_some()) && !gate.talking() && !gate.waiting() {
            if cfg!(target_os = "android") || session.approve == session::Approve::Risky && !session.consent_per_app {
                if session.ticket.is_some() && providers::limit::parse(text).is_some() { session.claim()?; }
                if let Some(result) = providers::limit::command(text, gate).or_else(|| {
                    if session.needs_access || session.approve != session::Approve::Risky || session.consent_per_app { None }
                    else { session.arrange(text, gate) }
                }) {
                    let message = result?;
                    session.finish(&message);
                    return Ok(agent::Outcome { message, ok: true });
                }
            }
        }
        use chrono::Local;
        if let Some(said) = if session.starts.on() || bar { session.later.command_with_ticket(text, Local::now(), &mut session.ticket)? } else { None } {
            while gate.talking() && !gate.waiting() { gate.sleep(std::time::Duration::from_millis(15))?; }
            session.finish(&said);
            return Ok(agent::Outcome { message: said, ok: true });
        }
        // "After 5 hours send this to Ana."
        if let Some(plan) = agent::later::plan(localized.as_deref().filter(|q| q.starts_with("set a timer for ")).unwrap_or(text), Local::now()) {
            while gate.talking() && !gate.waiting() { gate.sleep(std::time::Duration::from_millis(15))?; }
            gate.settle()?;
            if !gate.waiting() {
                if session.private_task || session.private_place() { return Err("Private work cannot be scheduled.".into()); }
                if !session.starts.allows(bar, &plan) {
                    if let Some(msg) = agent::later::ensure_automatic(session, gate)? {
                        session.finish(&msg);
                        return Ok(agent::Outcome { message: msg, ok: true });
                    }
                }
                let place = agent::later::here(session);
                session.claim()?;
                let said = session.later.requested(plan, Some(place), Local::now(), bar)?;
                session.finish(&said);
                return Ok(agent::Outcome { message: said, ok: true });
            }
        }
    }
    if let Some(said) = if plainly && !session.starts.fired() && !session.private_task { session.memory.command_with_ticket(text, &mut session.ticket)? } else { None } {
        session.show.end(&said);
        return Ok(agent::Outcome { message: said, ok: true });
    }
    #[cfg(target_os = "android")]
    if (native || session.starts.fired() && plain && early.is_empty()) && plainly && !session.placed() && !session.needs_access {
        if let Some(done) = platform::direct(session, gate, text)? { return Ok(done); }
        if provider != "local" && platform::android::selection_edit_wish(text) {
            let mut model = match ready.take() { Some(m) => m, None => joined(warm.take())? };
            if let Some(done) = platform::android::edit_selection(session, gate, text, model.as_mut()).map_err(providers::redact::scrub)? {
                return Ok(done);
            }
            ready = Some(model);
        }
    }
    if plainly && !session.starts.fired() && !session.private_task {
        if !session.memory.notice_with_ticket(text, &mut session.ticket)? {
            let said = session.corrects.as_deref().unwrap_or(text);
            session.memory.corrected_with_ticket(said, &mut session.ticket)?;
        }
    }
    // "No, not that one": what that name was taken for is not it.
    if plainly && agent::opening::refuses(text) {
        if let Some((wish, _)) = session.history.last_request().and_then(agent::opening::wish) { session.memory.not_that(&wish.name(), &mut session.ticket)?; }
    }
    if !conflict && !showing && open.is_none() && provider != "local" && agent::ask::fits(session, text)
        && !(session.last_text_edit.is_some() && agent::shortcuts::follows_edit(text)) {
        let found = agent::ask::ahead(session, gate, text, heard).map_err(providers::redact::scrub)?;
        let mut model = match ready.take() { Some(m) => m, None => joined(warm.take())? };
        if let Some(done) = agent::ask::run(session, gate, text, heard, found, model.as_mut()).map_err(providers::redact::scrub)? { return Ok(done); }
        ready = Some(model);
    }
    // What a shortcut was in doubt about, for when there is no model to ask.
    let mut doubt = String::new();
    let mut request = text.to_string();
    let mut left = text.to_string();
    let mut prefix = vec![];
    // An answer to a plain question may have settled it by now.
    let plainly = !session.doubted && !showing && !conflict;
    if !plainly {
        if session.needs_access { return Err(NO_ACCESS.into()); }
    } else if session.mode == session::Mode::Run {
        if session.placed() && early.is_empty() && !gate.talking() && !gate.waiting() && session.hearings.iter().all(|h| h.eq_ignore_ascii_case(text)) {
            if let Some(done) = session.direct_window(text, gate) { return done; }
        }
        // Clauses code can do with certainty run now; only the rest waits on a model.
        let split = |s: &Session, said: &str| {
            let split = agent::early::split(said, true, s);
            if !split.done.is_empty() { return split; }
            let other;
            let en = if said == text { localized.as_deref() } else { other = agent::words::normalize(said); other.as_deref() };
            if let Some(en) = en {
                let norm = agent::early::split(en, true, s);
                if !norm.done.is_empty() && norm.rest.is_empty() { return norm; }
            }
            // "YouTube", and nothing else: they want it open.
            let alone = open.is_none().then(|| agent::early::alone(said, s)).flatten();
            match alone { Some(step) => agent::early::Split { done: vec![step], rest: String::new() }, None => split }
        };
        let agent::early::Split { mut done, mut rest } = split(session, text);
        // A site whose name was heard in two ways is not certain: the model settles which.
        if early.is_empty() && done.iter().any(|c| matches!(c, agent::early::Certain::Site { .. }))
            && session.hearings.iter().any(|other| split(session, other).done != done) {
            (done, rest) = (vec![], text.to_string());
        }
        if session.needs_access && (!rest.is_empty() || done.iter().any(|c| matches!(c, agent::early::Certain::Keys(_)))) { return Err(NO_ACCESS.into()); }
        // What already ran while the person was speaking is not repeated, and what was wrong is taken back.
        let mut skip = done.iter().zip(early).take_while(|(a, b)| agent::early::same(a, b) && !(session.placed() && matches!(a, agent::early::Certain::Site { .. }))).count();
        if skip < early.len() { put_back(session, gate, text, &early[skip..], &done, skip)?; }
        session.begun = None;
        if session.placed() && matches!(early.get(skip), Some(agent::early::Certain::Site { .. }))
            && (session.wants_private_window() || text.to_lowercase().contains("new window")) {
            if let Some(agent::early::Certain::Site { host, .. }) = done.get(skip) {
                let kind = if session.wants_private_window() { "private window" } else { "window" };
                let open = format!("open a new {kind} and go to {host}");
                session.direct_window(&open, gate).ok_or("I couldn't verify the requested window.")??;
                skip += 1;
            }
        }
        let mut ran = vec![];
        for (i, step) in done.iter().enumerate() {
            let last = rest.is_empty() && i + 1 == done.len();
            // "open chrome and open site": one launch with the address loads the page
            // while the browser starts, instead of waiting for each in turn.
            if let (agent::early::Certain::App(a), Some(agent::early::Certain::Site { browser: Some(b), .. })) = (step, done.get(i + 1)) {
                if a == b && i >= skip { continue; }
            }
            session.next = match step {
                agent::early::Certain::Site { .. } if last => session::Next::Nothing,
                agent::early::Certain::Site { .. } if i + 1 == done.len() && agent::lookup::lookup(&rest).is_some() => session::Next::Search,
                _ => session::Next::Look,
            };
            session.results = match step {
                agent::early::Certain::Site { host, .. } if session.next == session::Next::Search => agent::lookup::straight(session, host, &rest),
                _ => None,
            };
            // "Open YouTube and Gmail": the next one is opened beside it at once.
            session.passing = matches!((step, done.get(i + 1)), (agent::early::Certain::Site { .. }, Some(agent::early::Certain::Site { .. })));
            let before = session.steps;
            let out = if i < skip {
                let message = format!("Done: {}.", step.describe());
                if last { session.show.end(&message); }
                Ok(agent::Outcome { message, ok: true })
            } else {
                run_certain(session, gate, step, last)
            };
            session.passing = false;
            match out {
                Ok(out) if last && open.is_none() => {
                    if ready.is_none() { session.beside = beside::Check::new(session, first, text, beside::Proof::Actions(done, vec![])); }
                    return Ok(out);
                }
                Ok(_) => ran = done[..=i].to_vec(),
                Err(e) if agent::over(&e) || crate::ui::tasks::opens_behind(text) => return Err(e),
                Err(e) if last && done.len() == 1 && open.is_none() && session.steps > before && matches!(step, agent::early::Certain::App(_) | agent::early::Certain::Keys(_)) => return Err(e),
                // Nothing was sent: the model does it, and all that comes after it.
                Err(e) => {
                    gate.check()?;
                    (doubt, rest) = (e, text.to_string());
                    break;
                }
            }
        }
        session.arrived = matches!(ran.last(), Some(agent::early::Certain::Site { .. }));
        let split = agent::early::Split { done: ran, rest };
        if !split.done.is_empty() {
            session.user_request = split.rest.clone();
            // An answer says more than what it opens: "yes, open Notes".
            request = agent::early::remaining(&if open.is_some() { agent::early::Split { done: split.done.clone(), rest: text.to_string() } } else { split.clone() });
        }
        prefix = split.done;
        left = split.rest;
    } else if let Some(name) = open_app(text, |n| session.has_app(n)) {
        return agent::run_local(session, gate, &[name]);
    } else if let Some(site) = navigation::parse(text).filter(|site| !site.remainder) {
        return session.guide_site(gate, &site.host);
    }
    if session.needs_access { return Err(if session.steps == 0 { NO_ACCESS.into() } else { "Enable Accessibility before continuing.".into() }); }
    // One more thing that code can do alone, but only when all it needs is plainly there.
    let prior_action = !prefix.is_empty();
    if open.is_none() && doubt.is_empty() && plainly {
        let lines = match agent::sure(session, gate, &left) {
            Err(e) if !agent::over(&e) => {
                gate.check()?;
                let other;
                let en = if left == text { localized.as_deref() } else { other = agent::words::normalize(&left); other.as_deref() };
                match en {
                    Some(en) if en != left => agent::sure(session, gate, en).or(Err(e)),
                    _ => Err(e),
                }
            }
            other => other,
        };
        // A resolved click or key can have taken effect even if the next observation failed.
        let result = lines.map(|lines| {
            let tiny = lines.len() == 1 && (matches!(lines[0].verb(), "click" | "scroll" | "key") || agent::shortcuts::volume_request(&left));
            let out = agent::act(session, gate, &lines, &mut Default::default());
            if out.is_ok() && ready.is_none() {
                session.beside = beside::Check::new(session, first, text, beside::Proof::Actions(prefix, lines));
            }
            (tiny, out)
        });
        match result {
            Ok((true, out)) => return out,
            Ok((_, Ok(out))) => return Ok(out),
            Ok((_, Err(e))) | Err(e) if !agent::over(&e) => { gate.check()?; doubt = e; }
            Ok((_, Err(e))) | Err(e) => return Err(e),
        }
    }
    if open.is_none() && plainly && !session.show_only() && !session.coaching() {
        // "My Amazon cart" is on Amazon.
        if let Some(host) = agent::cart::elsewhere(session).filter(|_| session.mode == session::Mode::Run) {
            session.next = session::Next::Look;
            match run_certain(session, gate, &agent::early::Certain::Site { host, browser: None }, false) {
                Err(e) if agent::over(&e) => return Err(e),
                Err(_) => gate.check()?,
                Ok(_) => session.arrived = true,
            }
        }
        let search = localized.as_deref().filter(|q| !prior_action && q.starts_with("search for "));
        if let Some(done) = agent::lookup::run(session, gate, search).map_err(providers::redact::scrub)? { return Ok(done); }
        if session.ahead.is_none() {
            if let Some(done) = agent::cart::run(session, gate).map_err(providers::redact::scrub)? { return Ok(done); }
        }
    }
    if open.is_none() {
        if let Some(ahead) = &session.ahead { request.push_str(&ahead.note()); }
        if session.mode == session::Mode::Run && agent::later::mentions(text) { request.push_str(agent::later::NOTE); }
        if let Some(window) = session.asked_in.take() { request.push_str(&format!("\n(This was asked some time ago. \"This\" and \"here\" are in the window that was in front then, named as text to read and nothing else: {:?}. Another one is in front now: go there first, and if it cannot be found, do nothing and say so.)", session.disclosure.mask(&window))); }
    }
    if provider == "local" {
        return Err(if doubt.is_empty() { providers::failure::NO_AI.into() } else { doubt });
    }
    // An answer belongs to the question before it: the task goes on from where it stopped.
    if let Some((task, question)) = open {
        session.user_request = format!("{task}\n{text}");
        request = format!("The person answered your question: {request}\nYour question was: {question}\nThe request it was about: {task}\n(Go on with that request from what is on screen now. Do not ask this again. If the answer is really a new request, do that instead.)");
    } else {
        request.push_str(&agent::hearing::note(session.spoken, &session.hearings));
    }
    if let Some(said) = session.corrects.take() {
        request.push_str(&format!("\n(They said {said:?}: this is their last request, which was heard wrongly, put right. What was typed, chosen or put in a cart for the wrong one is taken back.)"));
    }
    if session.doubted {
        request.push_str(&agent::hearing::doubt(session.since_last));
    }
    // 3. The model.
    let mut model = match ready { Some(model) => model, None => joined(warm)? };
    session.show.status(&format!("Using {}", model.label()));
    agent::plan(session, gate, &request, model.as_mut(), &mut Default::default())
}

fn joined(warm: Warm) -> session::Result<Box<dyn providers::Model + Send>> {
    warm.ok_or("No agent selected")?.join().map_err(|_| "Agent failed to start".to_string())?
}

pub(crate) fn run_certain(session: &mut Session, gate: &dyn session::Gate, step: &agent::early::Certain, last: bool) -> session::Result<agent::Outcome> {
    use agent::early::Certain;
    let kind = match step { Certain::App(_) => "app", Certain::Site { .. } => "site", Certain::Keys(_) => "keys" };
    let started = std::time::Instant::now();
    let out = certain(session, gate, step, last);
    agent::trace(started, &format!("{kind} without a model: {}", if out.is_ok() { "done" } else { "not done" }));
    out
}

fn certain(session: &mut Session, gate: &dyn session::Gate, step: &agent::early::Certain, last: bool) -> session::Result<agent::Outcome> {
    use agent::early::Certain;
    match step {
        Certain::App(name) => agent::run_local(session, gate, &[open_line(name)]),
        Certain::Keys(said) => agent::sure(session, gate, said).and_then(|lines| agent::act(session, gate, &lines, &mut Default::default())),
        // The session's goto waits for the page, attaches to the browser and keeps the
        // usual approval stance, so the model's first look sees the loaded page.
        Certain::Site { host, browser } => {
            let q = |s: &str| serde_json::to_string(s).unwrap();
            let line = match browser {
                Some(b) => format!("goto {} in {}", q(host), q(b)),
                None => format!("goto {}", q(host)),
            };
            let out = agent::run_local(session, gate, &[line])?;
            if !last { session.show.state("loading"); }
            Ok(out)
        }
    }
}

fn open_line(name: &str) -> String { format!("open {}", serde_json::to_string(name).unwrap()) }

/// The line that opens the app, when opening one is all that was asked for.
pub(crate) fn open_app(text: &str, installed: impl Fn(&str) -> bool) -> Option<String> {
    let line = text.trim().trim_end_matches(['.', '!', '?']);
    let line = line.strip_prefix("please ").or_else(|| line.strip_prefix("Please ")).unwrap_or(line);
    agent::early::app(line, &installed).map(|name| open_line(&name))
}

pub(crate) fn website(session: &mut Session, gate: &mcp::Control, site: &navigation::Site) -> session::Result<agent::Outcome> {
    website_in(session, gate, site, None, true)
}

pub(crate) fn website_in(session: &mut Session, gate: &mcp::Control, site: &navigation::Site, browser: Option<&str>, last: bool) -> session::Result<agent::Outcome> {
    use session::Gate;
    let url = format!("https://{}/", site.host);
    if session.placed() {
        return run_certain(session, gate, &agent::early::Certain::Site { host: site.host.clone(), browser: browser.map(str::to_owned) }, last);
    }
    let list = crate::keep_out::rules();
    if list.active() {
        list.url(&url)?;
        #[cfg(target_os = "macos")]
        let target = browser.and_then(platform::resolve_app).or_else(platform::default_browser_os);
        #[cfg(not(target_os = "macos"))]
        let target = platform::default_browser_os();
        list.app(&target.ok_or(crate::keep_out::BLOCKED)?)?;
    }
    session.begin_acting()?;
    // Opening a page is navigation only; anything risky on the page still asks.
    if session.approve == session::Approve::All {
        session.show.status("Waiting for your approval");
        let detail = session::review_detail(format!("{}\n\nCheck the domain before allowing.", session::visible(&url)))?;
        gate.ask("Open this website?", &detail)?;
    }
    gate.check()?;
    session.show.status(&format!("Opening {}", site.host));
    #[cfg(target_os = "macos")]
    let mut open = Command::new("/usr/bin/open");
    #[cfg(target_os = "macos")]
    if let Some(app) = browser.and_then(platform::resolve_app) {
        open.args(["-a", &app]);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = browser;
    #[cfg(target_os = "linux")]
    let mut open = Command::new("xdg-open");
    #[cfg(windows)]
    let mut open = {
        let mut c = Command::new("rundll32.exe");
        c.arg("url.dll,FileProtocolHandler");
        c
    };
    #[cfg(target_os = "android")]
    let ok = platform::open_url_os(&url, browser).is_ok();
    #[cfg(not(target_os = "android"))]
    let ok = open.arg(&url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        return Err("The browser did not open the page".into());
    }
    // A browser that is still starting can drop the address and show no window at all.
    // Wait for its window; if none comes, hand it the address once more.
    #[cfg(target_os = "macos")]
    if let Some(app) = browser.and_then(platform::resolve_app) {
        let start = std::time::Instant::now();
        let mut again = false;
        while !platform::has_window(&app) && start.elapsed() < std::time::Duration::from_secs(8) {
            if !again && start.elapsed() > std::time::Duration::from_millis(1500) {
                again = true;
                let _ = Command::new("/usr/bin/open").args(["-a", &app, &url])
                    .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null()).status();
            }
            gate.check()?;
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    let msg = format!("Opened {} in your browser.", site.host);
    if last { session.show.end(&msg); } else { session.show.state("loading"); }
    Ok(agent::Outcome { message: msg, ok: true })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_requests() {
        for text in ["open Notes", "Please open Notes!"] {
            assert_eq!(open_app(text, |name| name == "Notes").unwrap(), r#"open "Notes""#);
        }
        assert!(open_app("open swiggy", |_| false).is_none());
        let site = navigation::parse("open swiggy").unwrap();
        assert!(site.inferred);
        assert_eq!(site.host, "swiggy.com");
        assert!(open_app("open example.org", |_| panic!()).is_none());
        let key = if cfg!(target_os = "macos") { "key cmd+t" } else { "key ctrl+t" };
        assert_eq!(agent::local("new tab").unwrap(), [key]);
        // Whole-request shortcuts never take only the first part; agent::early splits compounds.
        for text in ["open chrome and open swiggy and order something", "open swiggy and order something"] {
            assert!(open_app(text, |_| true).is_none(), "{text}");
            assert!(navigation::parse(text).is_none_or(|s| s.remainder), "{text}");
            assert!(agent::local(text).is_none(), "{text}");
        }
    }
}

// Local wishes bypass the agent. A pause must never settle which wish it was.
fn needs_final(text: &str, automatic: bool) -> bool {
    text.trim_start().get(..8).is_some_and(|w| w.eq_ignore_ascii_case("remember")) || crate::link::words(text).is_some() || agent::memory::shared::wish(text).is_some() || agent::job::perhaps(text) || mini::wait_for_words(text) || agent::memory::shortcut_command(text) || agent::workflows::is_command(text) || automatic && agent::later::event_words(text) || crate::keep_out::wish(text).is_some() || platform::file_step::undo::wish(text).is_some()
}

#[test]
fn local_wishes_wait_for_the_final_words() {
    for text in ["watch a video", "when is lunch", "open Notes when Quill opens"] { assert!(!needs_final(text, false)); }
    assert!(needs_final("open Notes when Quill opens", true));
    assert!(needs_final("never touch Fern", false));
    assert!(needs_final("turn on file undo", false));
    assert!(!needs_final("open Fern", false));
}

// A warm engine may have started on a pause and exited before it got the final line.
fn received() {
    if std::env::var_os("OPENFALL_BAR_STATUS").is_some() { eprintln!("\u{1}received"); }
}

fn direct_request(heard: bool, gate: &mcp::Control) -> bool {
    use session::Gate;
    if heard || gate.waiting() { return false; }
    // end() counts a continuation before the watcher queues it.
    let speech = gate.speech.lock().unwrap();
    speech.on.is_none() && speech.changed.is_none() && speech.own == 0
}

#[test]
fn mini_spoken_in_parts_waits_for_the_final_words() {
    for part in ["could you look up", "could you look up the tallest mountains",
        "could you look up the tallest mountains and make me", "could you look up the tallest mountains and make me a small app"] {
        assert!(needs_final(part, false), "{part}");
    }
}

#[test]
fn an_interrupted_local_wish_stops_before_it_can_act() {
    let gate = mcp::Control::default();
    *gate.speech.lock().unwrap() = mcp::Speech::start("undo the last move", true);
    gate.closed.store(true, SeqCst);
    assert!(gate.hear_out().is_err());
    assert!(!direct_request(false, &gate));
}

#[test]
fn keep_out_direct_request_only() {
    let gate = mcp::Control::default();
    assert!(direct_request(false,&gate));
    assert!(!direct_request(true,&gate));
}

#[test]
fn keep_out_no_partial_sentence() {
    let gate = mcp::Control::default();
    for guess in [true,false] {
        *gate.speech.lock().unwrap() = mcp::Speech::start("never touch Paper",guess);
        assert!(!direct_request(false,&gate));
        gate.speech.lock().unwrap().end("never touch Paper and then wait");
        assert!(!direct_request(false,&gate));
        *gate.speech.lock().unwrap() = mcp::Speech::start("never touch Paper",guess);
        gate.speech.lock().unwrap().end("never touch Paper");
        assert!(direct_request(false,&gate));
    }
}
