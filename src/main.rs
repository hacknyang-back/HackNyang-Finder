#![windows_subsystem="windows"]
mod scan;
mod query;
mod model;
mod ui;
mod space;
mod plan;
mod digest;
fn main(){ui::run()}
#[cfg(test)] mod check;
