fn main() {
    std::process::exit(bench_disks::cli::run(std::env::args().skip(1).collect()));
}
