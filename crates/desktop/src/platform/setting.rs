use super::{command::{self,Ran}, Result};
use std::{process::Command,time::Duration};

const FAILED: &str = "Could not confirm that system setting.";
type Call<'a> = dyn FnMut(&str,&[&str]) -> Result<String> + 'a;

pub fn requested(words: &str) -> Option<String> {
    let words = words.trim().trim_end_matches(['.','!']).to_ascii_lowercase();
    let s = words.strip_prefix("please ").unwrap_or(&words);
    let (name,on) = if let Some(s) = s.strip_prefix("turn on ") { (s,true) }
        else if let Some(s) = s.strip_prefix("turn off ") { (s,false) }
        else {
            let s = s.strip_prefix("set ")?;
            let (what,n) = s.strip_prefix("the ").unwrap_or(s).split_once(" to ")?;
            let n = n.strip_suffix('%').or_else(|| n.strip_suffix(" percent")).unwrap_or(n).parse::<u8>().ok()?;
            return match what {
                "brightness" | "screen brightness" if n > 0 && n <= 100 && !cfg!(target_os="macos") => Some(format!("brightness {n}")),
                "volume" | "system volume" if n <= 100 && cfg!(target_os="linux") => Some(format!("volume {n}")),
                _ => None,
            };
        };
    let name = name.strip_prefix("the ").unwrap_or(name);
    let state = if on { "on" } else { "off" };
    match name.strip_prefix("system ").unwrap_or(name) {
        "dark mode" if !cfg!(windows) => Some(format!("dark {state}")),
        "do not disturb" if cfg!(target_os="linux") => Some(format!("quiet {state}")),
        "wi-fi" | "wifi" if on && !cfg!(windows) => Some("wifi on".into()),
        "bluetooth" if on && cfg!(target_os="linux") => Some("bluetooth on".into()),
        _ => None,
    }
}

fn change(what: &str, os: &str, call: &mut Call) -> Result<()> {
    let (key,value) = what.split_once(' ').ok_or(FAILED)?;
    let on = match value { "on" => true, "off" => false, _ if matches!(key,"brightness"|"volume") => false, _ => return Err(FAILED.into()) };
    let percent = || value.parse::<u8>().ok().filter(|n| *n <= 100 && (*n > 0 || key == "volume")).ok_or(FAILED);
    let ok = match (os,key) {
        ("macos","dark") => {
            let state = on.to_string();
            call("/usr/bin/osascript",&["-e",&format!("tell application \"System Events\" to set dark mode of appearance preferences to {state}")])?;
            call("/usr/bin/osascript",&["-e","tell application \"System Events\" to get dark mode of appearance preferences"])? == state
        }
        ("macos","wifi") if on => {
            let tool = "/usr/sbin/networksetup";
            let ports = call(tool,&["-listallhardwareports"])?;
            let dev = ports.lines().zip(ports.lines().skip(1)).find_map(|(p,d)| {
                if p.trim() != "Hardware Port: Wi-Fi" { return None; }
                d.strip_prefix("Device: en").and_then(|n| n.parse::<u16>().ok()).map(|n| format!("en{n}"))
            }).ok_or(FAILED)?;
            call(tool,&["-setairportpower",&dev,"on"])?;
            call(tool,&["-getairportpower",&dev])?.ends_with(": On")
        }
        ("linux","dark" | "quiet") => {
            let (schema,k,v) = if key == "dark" { ("org.gnome.desktop.interface","color-scheme",if on { "'prefer-dark'" } else { "'default'" }) }
                else { ("org.gnome.desktop.notifications","show-banners",if on { "false" } else { "true" }) };
            call("/usr/bin/gsettings",&["set",schema,k,v])?;
            call("/usr/bin/gsettings",&["get",schema,k])? == v
        }
        ("linux","wifi") if on => {
            call("/usr/bin/nmcli",&["radio","wifi","on"])?;
            call("/usr/bin/nmcli",&["radio","wifi"])? == "enabled"
        }
        ("linux","bluetooth") if on => {
            call("/usr/bin/bluetoothctl",&["power","on"])?;
            call("/usr/bin/bluetoothctl",&["show"])?.lines().any(|l| l.trim() == "Powered: yes")
        }
        ("linux","volume") => {
            let n = percent()?;
            call("/usr/bin/wpctl",&["set-volume","@DEFAULT_AUDIO_SINK@",&format!("{n}%")])?;
            call("/usr/bin/wpctl",&["get-volume","@DEFAULT_AUDIO_SINK@"])?.split_whitespace().nth(1)
                .and_then(|s| s.parse::<f64>().ok()).is_some_and(|v| (v*100.).round() == f64::from(n))
        }
        ("linux","brightness") => {
            let n = percent()?;
            call("/usr/bin/brightnessctl",&["-c","backlight","set",&format!("{n}%")])?;
            call("/usr/bin/brightnessctl",&["-c","backlight","-m","info"])?.split(',').nth(3) == Some(format!("{n}%").as_str())
        }
        ("windows","brightness") => {
            let n = percent()?;
            let tool = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
            let mut ps = |s: &str| call(tool,&["-NoProfile","-NonInteractive","-Command",s]);
            ps(&format!(r"$ErrorActionPreference='Stop'; Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightnessMethods -Filter 'Active=True' | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=[uint32]0;Brightness=[byte]{n}}} | Out-Null"))?;
            let got = ps("(Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightness -Filter 'Active=True').CurrentBrightness")?;
            !got.is_empty() && got.lines().all(|l| l.trim() == n.to_string())
        }
        _ => false,
    };
    if ok { Ok(()) } else { Err(FAILED.into()) }
}

pub fn run(what: &str,stop: &dyn Fn() -> bool) -> Result<Ran> {
    if cfg!(target_os="linux") && (what.starts_with("dark ") || what.starts_with("quiet ")) &&
        !std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|s| s.split(':').any(|d| d.eq_ignore_ascii_case("gnome"))) {
        return Err(FAILED.into());
    }
    change(what,std::env::consts::OS,&mut |tool,args| {
        if stop() { return Err(FAILED.into()); }
        let mut cmd = Command::new(tool);
        cmd.args(args).env("LC_ALL","C");
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut cmd,0x08000000);
        let ran = command::run(&mut cmd,Duration::from_secs(5),8192,stop).map_err(|_| FAILED)?;
        if ran.code != Some(0) || ran.cut || ran.late { return Err(FAILED.into()); }
        Ok(String::from_utf8_lossy(&ran.out).trim().to_owned())
    })?;
    Ok(Ran { out:format!("Confirmed {what}").into_bytes(),code:Some(0),..Default::default() })
}

#[test]
fn only_named_settings_and_verified_changes() {
    for words in ["turn off Wi-Fi","turn off bluetooth","turn on wifi and send","set brightness to 101%","turn on dark mode in a document"] { assert_eq!(requested(words),None); }
    for (os,what,answer) in [("linux","dark on","'prefer-dark'"),("linux","wifi on","enabled"),("linux","quiet on","false"),("linux","bluetooth on","Powered: yes"),("linux","volume 40","Volume: 0.40"),("linux","brightness 40","panel,backlight,4,40%,10"),("macos","dark on","true"),("windows","brightness 40","40")] {
        let mut count = 0;
        change(what,os,&mut |_,_| { count += 1; Ok(answer.into()) }).unwrap();
        assert_eq!(count,2);
        assert!(change(what,os,&mut |_,_| Ok("wrong".into())).is_err());
    }
    for key in ["wifi off","bluetooth off","volume 201","brightness 0"] {
        assert!(change(key,"linux",&mut |_,_| panic!()).is_err());
    }
}
