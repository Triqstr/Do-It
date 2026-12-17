// Only used to try the phone app on a PC (cargo run). On Android, lib.rs is the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    do_it_phone_lib::run()
}
