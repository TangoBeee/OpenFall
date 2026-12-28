use openfall_link::{
    hex, key,
    local::Local,
    relay::{self, Endpoint},
    Identity, Member, Replica, Result, Vault,
};
use std::{
    io::{self, Write},
    net::TcpListener,
    path::Path,
};

const USAGE:&str="Use link invite NAME PORT, join NAME PORT ROOM, refresh ROOM, remove NAME, sync, backup FILE or restore NAME PORT FILE. Supply the relay access key on stdin for a new link.";
fn line() -> Result<String> {
    let mut text = String::new();
    io::stdin().read_line(&mut text).map_err(|_| USAGE)?;
    Ok(text.trim().into())
}
fn endpoint(port: &str) -> Result<Endpoint> {
    let address = format!("127.0.0.1:{port}").parse().map_err(|_| USAGE)?;
    eprintln!("Relay access key on stdin");
    Ok(Endpoint { address, access: key(&line()?)? })
}
fn confirm(peer: &Member, code: &str) -> bool {
    eprintln!("Pair with {:?} for shared memory? Type yes only if both screens show {code}.", peer.name);
    line().is_ok_and(|s| s == "yes")
}
pub fn serve(args: &[String]) -> Result<()> {
    let [port, file] = args else {
        return Err("Use relay PORT DATABASE with a 64-digit hexadecimal access key on stdin.");
    };
    let ep = endpoint(port)?;
    let listener = TcpListener::bind(ep.address).map_err(|_| "Cannot bind the relay port.")?;
    relay::serve(listener, Path::new(file), ep.access)
}
pub fn command(args: &[String]) -> Result<()> {
    let dir = crate::providers::config_dir().ok_or("No private settings folder.")?;
    let path = dir.join("linked.db");
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let prepare = || std::fs::create_dir_all(&dir).map_err(|_| "Cannot create private settings folder.");
    match args.as_slice() {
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
        ["sync"] => Local::load(&path)?.sync()?,
        ["remove", name] => {
            let mut local = Local::load(&path)?;
            let id = local.replica.vault().members().iter().find(|m| m.name == *name).ok_or(USAGE)?.sign;
            local.remove(id)?;
            println!("Refresh remaining devices and make a new recovery kit.");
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
