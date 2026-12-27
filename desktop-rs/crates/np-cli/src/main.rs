fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let cmd = args.next().unwrap_or_default();
    let arg = args.collect::<Vec<_>>().join(" ");
    if arg.trim().is_empty() {
        return Err("np-cli search TEXTO | info VIDEO_ID | channel UC_ID".into());
    }
    let result = np_extractor::Pool::new()?.submit(cmd, arg)?.recv()??;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
