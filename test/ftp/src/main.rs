//! ftp-demo: run both ends of an FTP retrieval that the client aborts
//! partway, with four copies of expectb on four threads that signal one
//! another. It takes no arguments, runs examples/ftp's scripts, and exits
//! 0 if every one succeeded and 1 if not.

/// Counts what each thread allocates, so that each copy's run is checked
/// to allocate nothing, as its default asks
#[global_allocator]
static ALLOCATOR: libexpectb::alloc::Counting = libexpectb::alloc::Counting;

/// Run the demonstration and exit with its status.
fn main() {
    if std::env::args().len() > 1 {
        eprintln!("usage: ftp-demo");
        std::process::exit(2);
    }
    if let Err(message) = expectb_ftp::run(&expectb_ftp::scripts()) {
        eprintln!("ftp-demo: {}", message);
        std::process::exit(1);
    }
}
