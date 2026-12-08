//! ftp-demo: run both ends of an FTP retrieval that the client aborts
//! partway, with four copies of expectb on four threads that signal one
//! another. Its one argument, 127.0.0.1 if it isn't given, is the address
//! of this host to use, IPv4 or IPv6. It runs examples/ftp's scripts, and
//! exits 0 if every one succeeded and 1 if not.

/// Counts what each thread allocates, so that each copy's run is checked
/// to allocate nothing, as its default asks
#[global_allocator]
static ALLOCATOR: libexpectb::alloc::Counting = libexpectb::alloc::Counting;

/// Run the demonstration and exit with its status.
fn main() {
    let mut args = std::env::args().skip(1);
    let ip = args
        .next()
        .unwrap_or_else(|| "127.0.0.1".to_string())
        .parse();
    let (Ok(ip), None) = (ip, args.next()) else {
        eprintln!("usage: ftp-demo [address]");
        std::process::exit(2);
    };
    if let Err(message) = expectb_ftp::run(&expectb_ftp::scripts(), ip) {
        eprintln!("ftp-demo: {}", message);
        std::process::exit(1);
    }
}
