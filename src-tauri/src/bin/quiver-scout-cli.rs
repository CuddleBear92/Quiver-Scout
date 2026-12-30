fn main() {
    let (dir, args) = quiver_scout::cli::split_args();
    match quiver_scout::cli::run(dir, &args) {
        Ok(n) => std::process::exit(n),
        Err(e) => {
            eprintln!("{e:#}");
            std::process::exit(1)
        }
    }
}
