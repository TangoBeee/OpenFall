use crate::voice::whisper;

pub(crate) fn dictate_command(args: &[String]) -> Result<bool, String> {
    if args.first().map(String::as_str) != Some("dictate") { return Ok(false); }
    if args.len() != 1 { return Err("Usage: openfall dictate".into()); }
    Ok(true)
}

pub(crate) fn dictate() -> Result<(), String> {
    println!("{}", whisper::dictate()?);
    Ok(())
}
