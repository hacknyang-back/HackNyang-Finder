#![windows_subsystem="windows"]
mod scan;
mod query;
mod model;
mod ui;
mod space;
fn main(){ui::run()}
#[cfg(test)] mod check;
