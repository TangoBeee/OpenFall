mod agent;
mod capture;
mod cli;
mod engine;
mod keep_out;
mod record_words;
#[cfg(not(target_os = "android"))]
mod record_intent;
#[cfg(any(test, target_os = "linux"))]
mod record_pipeline;
mod link;
mod mcp;
mod net;
mod platform;
mod providers;
mod ui;
mod voice;
#[cfg(feature = "realtime")]
mod browser;

use cli::dictate::dictate_command;
use engine::session;
use providers::usage;
use std::env;
#[cfg(not(any(target_os = "macos", target_os = "android")))]
use ui::overlay;

const USAGE: &str = concat!("Openfall ", env!("CARGO_PKG_VERSION"), " — let your own agent use your desktop, visibly and safely.

  openfall mcp [--demo]                 MCP server for Claude Code, Codex, Cursor, …
  openfall notes APP [TEXT|--clear]      read, set or clear app instructions
  openfall memory [show|forget|on|off]   what it remembers between tasks, on this computer only
  openfall log [NUMBER|all|clear]        what it did for the last tasks, on this computer only
  openfall run [--provider P] [--model M] [--demo] [--dry-run|--guide]
                                         read one request on stdin and do it
                                         P: codex | claude | realtime | gemini-live | anthropic | openai | openrouter | ollama | lmstudio | gemini | NAME | local
  openfall dictate                       speak once; prints the text (needs whisper.cpp)
  openfall workflow list|show|run|save|forget   saved tasks with parameters
  openfall browser open https://…        open a page in Openfall's own browser profile
  openfall extension [status|on|off|pair]  optional browser extension bridge (off by default)
  openfall tools [status|list|on|off|add|enable|disable|remove|path]
                                         optional external MCP tools (off by default)
  openfall live [--provider P] [--model M] [--demo] [--events] [--mic]
                                         voice session (realtime or gemini-live); stdin: JSON lines with audio or text;
                                         --mic listens to the default microphone (Windows, Linux)
  openfall setup claude-code|codex|antigravity [--demo]
  openfall models add NAME --base-url URL --model M [--key-from-store NAME]
  openfall models test NAME              list server models before using --provider NAME
  openfall timing                        last 10 tasks, newest first (seconds model, silent model, doing, waiting, then extra requests)
  openfall spending [dollars|off]         today’s reported API costs and spending limit
  openfall usage                         daily token totals and estimated costs
  openfall key anthropic|openai|openrouter|gemini|NAME   store an API key (read from stdin); auto finds out whose it is
  openfall doctor                        check permissions and agents
  openfall relay PORT DATABASE           serve one encrypted vault on loopback
  openfall link                           pair devices and manage shared memory
  openfall agents                        list agents and models found on this computer");

/// On Windows every program one starts would also get the pipes one talks through, and hold them open
/// after the end. What is given on purpose is copied for that and still arrives.
#[cfg(windows)]
fn keep_pipes() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(which: u32) -> isize;
        fn SetHandleInformation(handle: isize, mask: u32, flags: u32) -> i32;
    }
    for which in [-10i32, -11, -12] {
        unsafe {
            let handle = GetStdHandle(which as u32);
            if handle != 0 && handle != -1 { SetHandleInformation(handle, 1, 0); }
        }
    }
}

fn main() {
    #[cfg(windows)]
    keep_pipes();
    #[cfg(not(any(target_os = "macos", target_os = "android")))]
    if env::args_os().nth(1).is_some_and(|a| a == "mini-js") && env::args_os().nth(2).is_none() {
        ui::serve_mini_js();
        return;
    }
    #[cfg(windows)]
    if ui::leave_console() { return; }
    #[cfg(target_os = "android")]
    if let Ok(parent) = std::env::var("OPENFALL_PARENT") {
        // Check after arming the signal in case the service died during startup.
        unsafe {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL as libc::c_ulong, 0, 0, 0) != 0
                || parent.parse().ok() != Some(libc::getppid()) { std::process::exit(1); }
        }
    }
    #[cfg(target_os = "macos")]
    if !matches!(env::args().nth(1).as_deref(),Some("relay" | "link")) { platform::load_layout(); }
    if let Err(e) = run() {
        #[cfg(target_os = "android")]
        {
            let (action,words) = providers::failure::phone_error(&e);
            eprintln!("\u{1}problem {action} {words}");
        }
        #[cfg(not(target_os = "android"))]
        eprintln!("{}", agent::for_person(&e.to_string()));
        #[cfg(not(any(target_os = "macos", target_os = "android")))]
        if matches!(env::args().nth(1).as_deref(), None | Some("--summoned")) { ui::tell_failure(&e.to_string()); }
        std::process::exit(1)
    }
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if dictate_command(&args)? {
        return cli::dictate::dictate();
    }
    let demo = args.iter().any(|s| s == "--demo");
    match args.first().map(String::as_str) {
        #[cfg(target_os="macos")]
        Some("--tidy-dictation") => voice::tidy::helper(&args)?,
        #[cfg(target_os = "android")]
        Some("phone-record-app") => {
            let rules = keep_out::current();
            if args[1..].iter().any(|name| rules.app(name).is_err()) { std::process::exit(2); }
        }
        #[cfg(target_os = "android")]
        Some("phone-typing-starts") => println!("{}", serde_json::json!(voice::typing::start_phrases())),
        Some("relay") => link::serve(&args[1..])?,
        Some("link") => link::command(&args[1..])?,
        Some("agents") => cli::agents::command(),
        Some("timing") => agent::times::print()?,
        Some("usage") => usage::print()?,
        Some("spending") => providers::limit::cli(&args[1..])?,
        Some("models") if args.len() > 1 => cli::models::command(&args[1..])?,
        Some("models") => cli::models::list(),
        #[cfg(feature = "realtime")]
        Some("browser") => cli::browser::command(&args[1..])?,
        #[cfg(feature = "realtime")]
        Some("extension") => cli::extension::command(&args[1..])?,
        Some("notes") => cli::notes::command(&args[1..])?,
        Some("tools") => cli::tools::command(&args[1..])?,
        Some("memory") => cli::memory::command(&args[1..])?,
        Some("instructions") => cli::memory::instructions(&args[1..])?,
        Some("look") => cli::memory::look(&args[1..])?,
        Some("mode") => cli::memory::mode(&args[1..])?,
        Some("--menu-state") => cli::memory::menu_state()?,
        Some("--overview") => cli::memory::overview(args.get(1).map(String::as_str)),
        Some("checkpoint") => agent::checkpoint::command(&args[1..]),
        Some("later") => cli::memory::later(&args[1..])?,
        Some("log") => cli::memory::log(&args[1..])?,
        Some("doctor") => cli::doctor::doctor(),
        Some("workflow") => cli::workflow::command(&args[1..], demo)?,
        Some("watch") => cli::watch::command(&args[1..], demo)?,
        #[cfg(feature = "live")]
        Some("live") => cli::live::live(
            flag(&args, "--provider").unwrap_or_else(|| "realtime".into()),
            flag(&args, "--model").unwrap_or_default(),
            demo,
            args.iter().any(|a| a == "--events"),
            args.iter().any(|a| a == "--mic"),
        )?,
        Some("key") => cli::key::command(&args)?,
        #[cfg(feature = "realtime")]
        Some("signin" | "signout") => providers::signin::command(&args),
        Some("update") => net::upgrade::command(&args[1..])?,
        Some("plan") if args.get(1).is_some_and(|a| a == "open") => if let Err(e) = providers::plan::open() { println!("{e}") }, // the bar shows what stands here
        Some("plan") => println!("{}", providers::plan::status()?),
        Some("mcp") => cli::mcp::command(demo),
        Some("run") => cli::run::request(
            flag(&args, "--provider").unwrap_or_else(|| "codex".into()),
            flag(&args, "--model").unwrap_or_default(),
            demo,
            match (args.iter().any(|a| a == "--dry-run"), args.iter().any(|a| a == "--guide")) {
                (true, true) => return Err("Choose one mode".into()),
                (true, _) => session::Mode::DryRun,
                (_, true) => session::Mode::Guide,
                _ => session::Mode::Run,
            },
        )?,
        Some("setup") => cli::setup::setup(&args)?,
        #[cfg(target_os = "macos")]
        Some("--record-intent") if args.len() == 3 => {
            let mut text = String::new();
            std::io::stdin().read_line(&mut text).map_err(|_| "Missing recording request")?;
            println!("{}", record_intent::interpret(text.trim_end(), &args[1], &args[2])?);
        }
        #[cfg(target_os = "macos")]
        Some("--recording-windows") => platform::recording_windows()?,
        #[cfg(target_os = "macos")]
        Some("--release-apps") => if let Some(bar) = args.get(1).and_then(|p| p.parse().ok()) { platform::release_apps(bar) },
        #[cfg(not(any(target_os = "macos", target_os = "android")))]
        Some("--review") => ui::run(true)?,
        #[cfg(not(any(target_os = "macos", target_os = "android")))]
        Some("--summoned") => ui::run_summoned()?,
        #[cfg(not(any(target_os = "macos", target_os = "android")))]
        Some("--shortcut-agent") => ui::shortcut::run_agent()?,
        #[cfg(not(any(target_os = "macos", target_os = "android")))]
        Some("--overlay") => overlay::run()?,
        #[cfg(not(any(target_os = "macos", target_os = "android")))]
        None | Some("--dictation") => ui::run(false)?,
        Some("--version" | "-V") => println!("openfall {}", env!("CARGO_PKG_VERSION")),
        _ => println!("{USAGE}"),
    }
    Ok(())
}
