mod tasks;
#[cfg(any(windows,target_os="linux"))]
pub(crate) use tasks::awake;
#[cfg(target_os = "linux")]
pub(crate) use tasks::login_state;
use openfall_link::{
    hex, key,
    local::Local,
    relay::{self, Endpoint},
    Identity, Member, Replica, Result, Vault,
};
use std::{
    io::{self, BufRead, Read, Write},
    net::{TcpListener, UdpSocket},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const USAGE:&str="Use link Linked devices is in Openfall’s settings. Terminal commands are invite NAME PORT, join NAME PORT ROOM, refresh ROOM, remove NAME, sync, backup FILE and restore NAME PORT FILE. For loopback pairing, supply the relay access key on stdin.";
fn line() -> Result<String> {
    let mut text = String::new();
    io::stdin().lock().take(8192).read_line(&mut text).map_err(|_| USAGE)?;
    Ok(text.trim().into())
}
fn endpoint(port: &str) -> Result<Endpoint> {
    let address = format!("127.0.0.1:{port}").parse().map_err(|_| USAGE)?;
    eprintln!("Relay access key on stdin");
    Ok(Endpoint { address, access: key(&line()?)?, url: None, direct: false })
}
fn confirm(peer: &Member, code: &str) -> bool {
    eprintln!("Pair with {:?} for shared memory? Type yes only if both screens show {code}.", peer.name);
    line().is_ok_and(|s| s == "yes")
}
pub fn serve(args: &[String]) -> Result<()> {
    match args {
        [mode, file] if matches!(mode.as_str(), "add-vault" | "remove-vault") => {
            relay::provision(Path::new(file), key(&line()?)?, mode == "add-vault")
        }
        [port, file, multi] if multi == "--multi" => {
            let listener = TcpListener::bind(format!("127.0.0.1:{port}")).map_err(|_| "Cannot bind the relay port.")?;
            relay::serve(listener, Path::new(file), None)
        }
        [port, file] => {
            let ep = endpoint(port)?;
            let listener = TcpListener::bind(ep.address).map_err(|_| "Cannot bind the relay port.")?;
            relay::serve(listener, Path::new(file), Some(ep.access))
        }
        _ => Err("Use relay PORT DATABASE --multi, or relay add-vault/remove-vault DATABASE with an access key on stdin."),
    }
}

fn database() -> Option<PathBuf> {
    crate::providers::config_dir().map(|dir| dir.join("linked.db"))
}

pub fn sync_soon() {
    if cfg!(test) { return; }
    if let Some(path) = database().filter(|p| p.is_file()) {
        let _ = std::thread::Builder::new().spawn(move || sync_after_change(&path));
    }
}

pub fn sync_after_change(path: &Path) {
    if cfg!(test) || database().as_deref() != Some(path) { return; }
    let Ok(exe) = std::env::current_exe() else { return };
    if let Ok(mut child) = Command::new(exe).args(["link", "sync"]).env_remove("OPENFALL_PARENT")
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
    {
        let _ = std::thread::Builder::new().spawn(move || { let _ = child.wait(); });
    }
}

pub fn words(text: &str) -> Option<bool> {
    let text = crate::agent::memory::strip_wake(text.trim()).trim_end_matches(['.', '!', '?']).trim().to_ascii_lowercase();
    match text.as_str() {
        "link my phone" | "link a device" => Some(true),
        "unlink my phone" | "unlink a device" => Some(false),
        _ => None,
    }
}

#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct Pairing {
    name: String,
    address: String,
    #[serde(default)]
    access: String,
    #[serde(default)]
    share: bool,
    #[serde(default)]
    room: String,
}

fn event(kind: &str, data: serde_json::Value) {
    println!("{}", serde_json::json!({"event": kind, "data": data}));
    let _ = io::stdout().flush();
}

fn check_words(code: &str) -> String {
    let colors = ["red","blue","gold","green","pink","white","black","grey","lime","plum","tan","teal","navy","mint","rose","peach"];
    let things = ["bell","boat","cat","dog","fish","gate","hat","kite","leaf","moon","pear","rock","star","tree","van","wheel"];
    let digits = b"0123456789abcdef";
    let index = |b| digits.iter().position(|&d| d == b).unwrap();
    code.as_bytes().chunks_exact(2).map(|p| format!("{} {}", colors[index(p[0])], things[index(p[1])]))
        .collect::<Vec<_>>().join(", ")
}

fn home_code(code: &str) -> Result<[u8; 32]> {
    let compact = code.replace('-', "").to_ascii_lowercase();
    if compact.len() == 16 { key(&format!("{compact:0<64}")) } else { key(&compact) }
}

fn confirm_ui(peer: &Member, code: &str) -> bool {
    event("confirm", serde_json::json!({"name": peer.name, "code": check_words(code)}));
    line().is_ok_and(|s| s == "yes")
}

fn lan_listener() -> Result<TcpListener> {
    // Get the address selected by the routing table without sending a packet.
    let socket = UdpSocket::bind("0.0.0.0:0").map_err(|_| "Cannot find the local network address.")?;
    socket.connect("192.0.2.1:9").map_err(|_| "Enter this device’s local network address and port.")?;
    let ip = socket.local_addr().map_err(|_| "Cannot find the local network address.")?.ip();
    Endpoint::direct((ip, 1).into())?;
    TcpListener::bind((ip, 0)).map_err(|_| "Cannot listen at the local network address.")
}

/// What the person calls this device, as far as the system tells.
fn device() -> String {
    let said = |program: &str, args: &[&str]| Command::new(program).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
    let name = if cfg!(target_os = "macos") { said("/usr/sbin/scutil", &["--get", "ComputerName"]) }
        else if cfg!(target_os = "android") { said("/system/bin/getprop", &["ro.product.model"]) }
        else if cfg!(windows) { std::env::var("COMPUTERNAME").ok() }
        else { std::fs::read_to_string("/etc/hostname").ok() };
    let name: String = name.unwrap_or_default().chars().filter(|c| !c.is_control()).take(30).collect();
    if name.trim().is_empty() { "This device".into() } else { name.trim().into() }
}

const INVITE: &str = "openfall://pair/";

/// All that the other device needs, in one line: for the camera, or to paste.
fn invitation(endpoint: &Endpoint, room: &[u8; 32]) -> String {
    match &endpoint.url {
        Some(url) => format!("{INVITE}{}{}/{}", hex(&endpoint.access), hex(room), url.trim_start_matches("wss://")),
        None => format!("{INVITE}{}/{}", endpoint.address, hex(&room[..8])),
    }
}
/// Such a line, or an address and a code as older versions show them.
fn invited(setup: &mut Pairing) {
    let text = setup.room.trim().to_owned();
    let Some((first, rest)) = text.strip_prefix(INVITE).and_then(|s| s.split_once('/')) else {
        if let Some((address, code)) = text.split_once(char::is_whitespace) {
            setup.address = address.into();
            setup.room = code.trim().into();
        }
        return;
    };
    if first.len() == 128 && first.bytes().all(|b| b.is_ascii_hexdigit()) {
        setup.access = first[..64].into();
        setup.room = first[64..].into();
        // A relay on this computer is for tests, and only a test build talks to one.
        setup.address = if rest.starts_with("ws://") { rest.into() } else { format!("wss://{rest}") };
    } else {
        setup.address = first.into();
        setup.room = rest.into();
    }
}

/// With a licence the devices meet through its service, so they find each other from anywhere.
fn hosted() -> Result<Option<Endpoint>> {
    use crate::providers::plan::{self, Way};
    if plan::address().is_none() || !crate::providers::has_key(plan::NAME) { return Ok(None); }
    let access = relay::room()?;
    let id = hex(&relay::access_id(&access));
    let mut way = plan::link(&id, false).map_err(|_| "Openfall's service cannot be reached right now.")?;
    if matches!(way, Way::Taken) {
        event("taken", serde_json::json!("Your plan links other devices already. Start over with this one?"));
        if line().is_ok_and(|s| s == "yes") { way = plan::link(&id, true).map_err(|_| "Openfall's service cannot be reached right now.")?; }
    }
    match way {
        Way::Open(url) => Endpoint::relay(&url, access).map(Some),
        // Without a paid plan they still meet at home.
        Way::Off => Ok(None),
        Way::Taken => Err("Join the other devices instead, from the one that started the link."),
    }
}
/// The service closes the way a week after it last saw the licence. Once a day is enough.
fn renew(path: &Path) {
    use crate::providers::plan;
    let Ok(access) = Local::load(path).map(|l| l.endpoint.url.is_some_and(|u| plan::address().is_some_and(|a| u.starts_with(&a.replacen("http", "ws", 1)))).then_some(l.endpoint.access)) else { return };
    let Some(access) = access.filter(|_| crate::providers::has_key(plan::NAME)) else { return };
    let seen = path.with_file_name("linked-seen");
    if seen.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|d| d.as_secs() < 86400)) { return; }
    if matches!(plan::link(&hex(&relay::access_id(&access)), false), Ok(plan::Way::Open(_))) { let _ = std::fs::write(seen, ""); }
}

fn pair_ui(path: &Path, joining: bool) -> Result<()> {
    let mut setup: Pairing = serde_json::from_str(&line()?).map_err(|_| "Invalid pairing details.")?;
    if joining { invited(&mut setup); }
    if setup.name.trim().is_empty() { setup.name = device(); }
    let from_setup = || {
        if setup.address.contains("://") { Endpoint::relay(&setup.address, key(&setup.access)?) }
        else { Endpoint::direct(setup.address.parse().map_err(|_| "Enter the computer’s local network address and port.")?) }
    };
    if joining && path.exists() { return Err("This device is already linked."); }
    let mut bound = None;
    let (me, endpoint, existing) = if path.exists() {
        let mut local = Local::load(path)?;
        if !local.is_admin() { return Err("Add devices on the computer that started the link."); }
        if local.is_host() {
            let listener = TcpListener::bind(local.endpoint.address).or_else(|_| lan_listener())?;
            local.move_host(listener.local_addr().map_err(|_| "Cannot find the local network address.")?)?;
            bound = Some(listener);
        }
        (local.identity().clone(), local.endpoint.clone(), true)
    } else {
        let hosted = if !joining && setup.address.is_empty() { hosted()? } else { None };
        let endpoint = if let Some(endpoint) = hosted {
            endpoint
        } else if !joining && setup.address.is_empty() {
            let listener = lan_listener()?;
            let endpoint = Endpoint::direct(listener.local_addr().map_err(|_| "Cannot find the local network address.")?)?;
            bound = Some(listener);
            endpoint
        } else { from_setup()? };
        (Identity::new(&setup.name)?, endpoint, false)
    };
    let prepare = || std::fs::create_dir_all(path.parent().ok_or(USAGE)?).map_err(|_| "Cannot create private settings folder.");
    if joining {
        let mut ch = endpoint.channel(&me, if endpoint.direct { home_code(&setup.room)? } else { key(&setup.room)? }, false, None, confirm_ui)?;
        prepare()?;
        Local::join_with_sharing(path, me, endpoint, &mut ch, Some(setup.share))?;
    } else {
        let mut room = relay::room()?;
        if endpoint.direct { room[8..].fill(0); }
        let listener = match bound {
            Some(listener) => Some(listener),
            None if endpoint.direct => Some(TcpListener::bind(endpoint.address).map_err(|_| "Cannot listen at that address.")?),
            None => None,
        };
        let address = endpoint.url.clone().unwrap_or_else(|| endpoint.address.to_string());
        let code = if endpoint.direct { hex(&room[..8]) } else { hex(&room) };
        let invitation = invitation(&endpoint, &room);
        let qr = relay::invitation_qr(&invitation)?;
        event("invite", serde_json::json!({"address": address, "room": code, "invitation": invitation, "qr":qr}));
        let mut tasks = false;
        let mut agree = |peer: &Member, code: &str| {
            event("confirm", serde_json::json!({"name":peer.name,"code":check_words(code),"home":"yes"}));
            let reply = line().unwrap_or_default();
            tasks = reply == "tasks";
            tasks || reply == "yes"
        };
        let mut ch = if let Some(listener) = &listener {
            endpoint.accept_invite(listener, &me, room, &mut agree)?
        } else {
            endpoint.channel(&me, room, true, None, &mut agree)?
        };
        prepare()?;
        let mut local = if existing {
            Local::load(path)?
        } else {
            let mut vault = Vault::new(&me)?;
            vault.add(&me, ch.peer.clone())?;
            Local::create_with_sharing(path, Replica::new(me.clone(), vault)?, endpoint, Some(setup.share))?
        };
        if local.identity().member() != me.member() { return Err("Device changed during pairing."); }
        local.invite(&mut ch)?;
        if tasks { local.allow_tasks(ch.peer.sign, true)?; }
    }
    event("done", serde_json::json!("Device linked."));
    Ok(())
}

pub fn command(args: &[String]) -> Result<()> {
    let dir = crate::providers::config_dir().ok_or("No private settings folder.")?;
    let path = dir.join("linked.db");
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let prepare = || std::fs::create_dir_all(&dir).map_err(|_| "Cannot create private settings folder.");
    match args.as_slice() {
        ["pair-ui" | "join-ui"] => {
            if let Err(message) = pair_ui(&path, args[0] == "join-ui") {
                event("error", serde_json::json!(message));
            }
        }
        ["devices-ui"] => {
            let data = if !path.exists() {
                serde_json::json!({"linked":false})
            } else {
                let local = Local::load(&path)?;
                let me = local.identity().member();
                let peers: Vec<_> = local.replica.vault().members().iter().filter(|m| m.sign != me.sign)
                    .map(|m| serde_json::json!({"name":m.name,"id":hex(&m.sign),"tasks":local.permits(m).to_string()})).collect();
                serde_json::json!({"linked":true,"admin":local.is_admin(),"computer":local.computer().map(|m| &m.name),"peers":peers})
            };
            println!("{data}");
        }
        ["phone"] => {
            if let Err(message) = tasks::phone(&path) { println!("{message}"); }
        }
        ["allow-ui" | "deny-ui"] => {
            Local::load(&path)?.allow_tasks(key(&line()?)?,args[0] == "allow-ui")?;
            println!("Device settings saved.");
        }
        ["listen" | "host"] if path.exists() => {
            let mut local = Local::load(&path)?;
            if !local.is_admin() || local.replica.vault().members().len() < 2 { return Ok(()); }
            if !local.endpoint.direct {
                drop(local);
                if args[0] == "host" { relay::serve_relay(&path, tasks::host(path.clone()))?; }
                return Ok(());
            }
            let mut bind = local.endpoint.address;
            // A listening socket follows IPv4 lease changes. Only accept LAN connections.
            if bind.is_ipv4() && !bind.ip().is_loopback() {
                bind.set_ip(std::net::Ipv4Addr::UNSPECIFIED.into());
            }
            let listener = TcpListener::bind(bind).or_else(|_| {
                bind.set_port(0);
                TcpListener::bind(bind)
            }).map_err(|_| "Cannot listen at the linked address.")?;
            let mut advertised = local.endpoint.address;
            advertised.set_port(listener.local_addr().map_err(|_| USAGE)?.port());
            local.move_host(advertised)?;
            drop(local);
            if args[0] == "host" {
                return relay::serve_home(listener, &path, Some(tasks::host(path.clone())));
            }
            std::thread::spawn(|| {
                let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
                std::process::exit(0)
            });
            relay::serve_direct(listener, &path)?;
        }
        ["listen" | "host" | "sync"] if !path.exists() => {}
        ["remove-ui"] => {
            let id = key(&line()?)?;
            let mut local = Local::load(&path)?;
            local.remove(id)?;
            drop(local);
            sync_after_change(&path);
            println!("Device removed.");
        }
        ["invite", name, port] => {
            let (me, ep) = if path.exists() {
                let local = Local::load(&path)?;
                (local.identity().clone(), local.endpoint.clone())
            } else {
                (Identity::new(name)?, endpoint(port)?)
            };
            let room = relay::room()?;
            println!("{}\nRoom {} (90 seconds)", relay::qr(&room)?, hex(&room));
            let mut ch = ep.channel(&me, room, true, None, confirm)?;
            prepare()?;
            let mut local = if path.exists() {
                Local::load(&path)?
            } else {
                let mut vault = Vault::new(&me)?;
                vault.add(&me, ch.peer.clone())?;
                Local::create(&path, Replica::new(me.clone(), vault)?, ep)?
            };
            if local.identity().member() != me.member() {
                return Err("Device changed during pairing.");
            }
            local.invite(&mut ch)?;
        }
        ["join", name, port, room] if !path.exists() => {
            let ep = endpoint(port)?;
            let me = Identity::new(name)?;
            let mut ch = ep.channel(&me, key(room)?, false, None, confirm)?;
            prepare()?;
            Local::join(&path, me, ep, &mut ch)?;
        }
        ["refresh", room] => {
            let local = Local::load(&path)?;
            let mut ch = local.endpoint.channel(local.identity(), key(room)?, false, None, confirm)?;
            drop(local);
            Local::load(&path)?.refresh(&mut ch)?;
        }
        ["sync"] => {
            renew(&path);
            Local::load(&path)?.sync()?
        }
        ["remove", name] => {
            let mut local = Local::load(&path)?;
            // Two of the same kind may have the same name: which one, only the settings can tell.
            let named: Vec<_> = local.replica.vault().members().iter().filter(|m| m.name == *name).map(|m| m.sign).collect();
            let [id] = named[..] else { return Err(if named.is_empty() { USAGE } else { "Several devices have this name. Remove the one in Linked devices." }) };
            local.remove(id)?;
            drop(local);
            sync_after_change(&path);
            println!("Device removed. Make a new recovery kit.");
        }
        ["backup", file] => {
            let mut local = Local::load(&path)?;
            local.sync()?;
            let (code, package) = local.replica.backup()?;
            std::fs::File::create_new(file)
                .and_then(|mut f| f.write_all(&package))
                .map_err(|_| "Cannot write recovery package.")?;
            println!("Keep this recovery code offline and separate from the package.\n{code}");
        }
        ["restore", name, port, file] if !path.exists() => {
            let ep = endpoint(port)?;
            eprintln!("Offline recovery code on stdin");
            let package = std::fs::read(file).map_err(|_| "Cannot read recovery package.")?;
            let replica = Replica::restore(name, &line()?, &package)?;
            prepare()?;
            Local::create(&path, replica, ep)?.sync()?;
        }
        _ => return Err(USAGE),
    }
    Ok(())
}

#[test]
fn link_home_invitation_round_trip() {
    let mut room = relay::room().unwrap();
    room[8..].fill(0);
    let code = hex(&room[..8]);
    assert_eq!(home_code(&code.to_uppercase()).unwrap(), room);
    assert!(home_code("123").is_err());
    let qr = relay::invitation_qr(&format!("openfall://pair/127.0.0.1:12345/{code}")).unwrap();
    assert!(qr.lines().all(|row| row.len() == qr.lines().count()));
    assert_ne!(check_words("1234567890"), check_words("1234567891"));
}

#[test]
fn link_invitation_is_one_line_with_all_in_it() {
    let read = |text: &str| { let mut s = Pairing { room: text.into(), ..Default::default() }; invited(&mut s); (s.address, s.access, s.room) };
    let mut room = [7; 32];
    let far = Endpoint::relay("wss://relay.example/v1/link/ab", [9; 32]).unwrap();
    assert_eq!(read(&invitation(&far, &room)), ("wss://relay.example/v1/link/ab".into(), hex(&[9; 32]), hex(&room)));
    room[8..].fill(0);
    let near = Endpoint::direct("192.168.1.7:4100".parse().unwrap()).unwrap();
    assert_eq!(read(&invitation(&near, &room)), ("192.168.1.7:4100".into(), String::new(), hex(&room[..8])));
    assert_eq!(read("192.168.1.7:4100 0707070707070707"), ("192.168.1.7:4100".into(), String::new(), "0707070707070707".into()));
    assert!(!device().is_empty());
}
