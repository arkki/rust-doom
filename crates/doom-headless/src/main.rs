//! No-window binary for tests and servers (ADR 0001, decision 2).

#![forbid(unsafe_code)]

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let refs: Vec<&str> = argv.iter().map(|s| s.as_str()).collect();
    match doom_headless::Args::parse(&refs).and_then(|args| doom_headless::run(&args)) {
        Ok(summary) => {
            println!(
                "doom-headless: {} ticks, exit requested: {}, state hash {:016x}",
                summary.ticks, summary.exit_requested, summary.state_hash
            );
        }
        Err(message) => {
            eprintln!("doom-headless: {message}");
            std::process::exit(1);
        }
    }
}
