#![cfg_attr(
    all(feature = "desktop", not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]
fn main() {
    let (dir, args) = quiver_scout::cli::split_args();
    #[cfg(feature = "desktop")]
    if args.is_empty() || args.first().is_some_and(|v| v == "gui") {
        if let Err(e) = quiver_scout::desktop::run(dir) {
            eprintln!("{e:#}");
            std::process::exit(1)
        }
        return;
    }
    match quiver_scout::cli::run(dir, &args) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("{e:#}");
            std::process::exit(1)
        }
    }
}
