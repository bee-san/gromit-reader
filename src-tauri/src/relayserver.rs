//! Gromit's relay on its own, with the Hachidori Relay add-on's command line,
//! so Hachidori's two-Chrome sharing test can run against it in place of the
//! add-on's server.py (scripts/dev/hachidori-relay.py). Not part of the app.
//!
//!   cargo run --features devserver --bin gromit-relay -- --port 18771
//!
//! Prints `listening <port>` once it's accepting, as server.py does.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let port = args
        .iter()
        .position(|a| a == "--port")
        .and_then(|i| args.get(i + 1))
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(8771);
    if port == 0 {
        eprintln!("gromit-relay needs a fixed --port");
        std::process::exit(2);
    }
    // serve() only returns when the port is taken; announce first, as the
    // listener is bound before the accept thread starts.
    std::thread::spawn(move || {
        if !gromit_reader_lib::relay::serve(port) {
            eprintln!("listen-failed {port}");
            std::process::exit(1);
        }
    });
    std::thread::sleep(std::time::Duration::from_millis(300));
    println!("listening {port}");
    loop {
        std::thread::park();
    }
}
