pub(crate) fn command(args: &[String]) -> Result<(), String> {
    crate::providers::save_key(args.get(1).map(String::as_str).unwrap_or(""))
}
