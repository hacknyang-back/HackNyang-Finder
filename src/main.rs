#![windows_subsystem = "windows"]

mod digest;
mod model;
mod plan;
mod query;
mod scan;
mod space;
mod ui;

#[cfg(test)]
mod check;
#[cfg(test)]
mod vault;

fn main() {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|s| s == "--read-document") {
        docs::child(&args.next().unwrap_or_default().to_string_lossy());
        return;
    }
    ui::run()
}
mod docs;
