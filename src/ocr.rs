//! 그림 속 글자. v0.7.0에서 채운다. 지금은 어떤 그림도 읽지 않는다.
use crate::list::State;
use std::fs::File;

pub fn readable(_ext: &str) -> bool {
    false
}
pub fn picture(_f: File, _ext: &str, _stop: &dyn Fn() -> bool) -> Option<(State, String)> {
    None
}
pub fn pages(_f: File, _stop: &dyn Fn() -> bool) -> Option<(State, String)> {
    Some((State::Image, String::new()))
}
