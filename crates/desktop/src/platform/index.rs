// Only paths inside the home folder qualify. The index can be stale.
use super::{command, files::*};
use std::{path::Path, process::Command, time::Duration};

#[cfg(windows)]
fn search(home: &Path) -> Command {
    let mut c = Command::new("powershell.exe");
    c.env("OPENFALL_SCOPE", home).args(["-NoProfile", "-NonInteractive", "-Command", r#"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$db = New-Object -ComObject ADODB.Connection
$db.Open('Provider=Search.CollatorDSO;Extended Properties="Application=Windows"')
$scope = $env:OPENFALL_SCOPE.Replace("'","''")
$rs = $db.Execute("SELECT System.ItemPathDisplay FROM SystemIndex WHERE SCOPE='file:$scope'")
while (!$rs.EOF) { [Console]::WriteLine($rs.Fields.Item(0).Value); $rs.MoveNext() }
"#]);
    c
}

#[cfg(not(windows))]
fn search(home: &Path) -> Command {
    let mut c = Command::new("locate");
    c.arg("-0").arg(home);
    c
}

pub(super) fn paths(home: &Path, want: &Want, stop: &dyn Fn() -> bool) -> Vec<Found> {
    let Ok(ran) = command::run(&mut search(home), Duration::from_millis(950), 16_000_000, stop) else { return vec![] };
    let sep = if cfg!(windows) { b'\n' } else { 0 };
    ran.out.split(|b| *b == sep).take_while(|_| !stop()).filter_map(|line| {
        let path = Path::new(std::str::from_utf8(line).ok()?.trim_end_matches('\r'));
        let rest = path.strip_prefix(home).ok()?;
        if excluded(rest, want.latest) || rest.components().any(|c| !matches!(c, std::path::Component::Normal(_))) { return None; }
        if fit(want, path, false).is_none() && fit(want, path, true).is_none() { return None; }
        if path.ancestors().take_while(|p| *p != home).any(Path::is_symlink) { return None; }
        at(path.into())
    }).collect()
}
