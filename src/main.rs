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
    ui::run()
}
