fn main() {
    let code = dustless::cli::run(std::env::args().skip(1).collect());
    std::process::exit(code);
}
