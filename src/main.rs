#![windows_subsystem = "windows"]

mod classify;
mod collections;
mod converter;
mod digest;
mod drawer;
mod memory;
mod model;
mod music;
mod plan;
mod query;
mod scan;
mod space;
mod ui;
mod visual;

#[cfg(test)]
mod check;
#[cfg(test)]
mod vault;

fn main() {
    let mut args = std::env::args_os().skip(1);
    let arg = args.next().unwrap_or_default();
    if arg == "--visual" {
        visual::child(&args.next().unwrap_or_default().to_string_lossy());
        return;
    }
    if arg == "--read-mp3" {
        music::child();
        return;
    }
    if arg == "--read-document" {
        docs::child(&args.next().unwrap_or_default().to_string_lossy());
        return;
    }
    ui::run()
}
mod docs;
