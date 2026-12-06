//! g733: controle do headset Logitech G733 via HID++ 2.0, sem o G HUB.
//!
//! Port em Rust (CLI) do projeto g733-control, de Felipe Romani (MIT).

mod bluevoice;
mod cli;
mod eq;
mod g733;
mod hidpp;
mod lights;
mod voice;
mod watch;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(cli::run(args));
}
