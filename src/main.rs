#![windows_subsystem = "windows"]

mod classify;
mod collections;
mod converter;
mod digest;
mod drawer;
mod engine;
mod find;
mod home;
mod list;
mod memory;
mod model;
mod music;
mod ocr;
mod plan;
mod query;
mod scan;
mod seal;
mod shell;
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
    if arg == "--find-text" {
        docs::text::child(&args.next().unwrap_or_default().to_string_lossy());
        return;
    }
    if arg == "--read-document" {
        docs::child(&args.next().unwrap_or_default().to_string_lossy());
        return;
    }
    home::run(std::env::args_os().skip(1).collect())
}
mod docs;
