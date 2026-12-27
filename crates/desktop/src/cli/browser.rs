use crate::{browser::{perform, session::Browser}, engine::session::Result};
use serde_json::json;
use std::{
    io::{self, BufRead},
    sync::mpsc,
    thread,
};

pub fn command(args: &[String]) -> Result<()> {
    let [verb, url] = args else {
        return Err("Expected browser open <https-url>".into());
    };
    if verb != "open" {
        return Err("Expected browser open".into());
    }
    if crate::keep_out::rules().active() { return Err(crate::keep_out::BLOCKED.into()); }
    let origin = crate::net::navigation::browser_origin(url)
        .ok_or("Expected HTTPS domain and path without credentials, query or fragment")?;
    let _lock = crate::engine::acting_lock::acquire()?;
    let (browser, mut cdp) = Browser::launch()?;
    cdp.open(url, origin)?;
    println!("{}", perform(&crate::mcp::Control::default(), &browser, &mut cdp, json!({"op":"list"}))?);
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        for line in io::stdin()
            .lock()
            .lines()
            .map_while(std::result::Result::ok)
        {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    loop {
        match rx.try_recv() {
            Ok(line) => {
                let cmd = serde_json::from_str(&line).map_err(|_| "Expected JSON command")?;
                let result =
                    perform(&crate::mcp::Control::default(), &browser, &mut cdp, cmd).unwrap_or_else(|error| json!({"error":error}));
                println!("{result}");
            }
            Err(mpsc::TryRecvError::Empty) => {
                cdp.poll()?;
            }
            Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
        }
    }
}
