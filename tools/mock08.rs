//! 변환 계약의 파이프 시험용 자식. 파일이나 네트워크를 열지 않는다.
use std::io::{self, Write};
fn main() {
    assert_eq!(std::env::args().nth(1).as_deref(), Some("--request"));
    let mut line = String::new();
    io::stdin().read_line(&mut line).unwrap();
    let id = line
        .split_once("\"id\":\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let emit = |event: &str, extra: &str| {
        println!("{{\"id\":\"{id}\",\"version\":1,\"event\":\"{event}\"{extra}}}");
        io::stdout().flush().unwrap();
    };
    if line.contains("\"preflight\"") {
        emit("ok", ",\"files\":[]");
        return;
    }
    emit("started", "");
    if line.contains("\"hang\"") {
        std::thread::sleep(std::time::Duration::from_secs(50));
        return;
    }
    if line.contains("\"cancel\"") {
        let mut cancel = String::new();
        assert!(io::stdin().read_line(&mut cancel).unwrap() > 0 && cancel.trim().is_empty());
        emit("error", ",\"files\":[],\"code\":\"CANCELLED\"");
        std::process::exit(1);
    }
    if line.contains("\"failed\"") {
        emit("error", ",\"files\":[],\"code\":\"CONVERSION\"");
        std::process::exit(1);
    }
    if line.contains("\"flood\"") {
        let _ = io::stderr().write_all(&vec![b'E'; 300000]);
    }
    emit("committed", ",\"file\":\"copy.jpg\",\"count\":1");
    if line.contains("\"partial\"") {
        emit("error", ",\"files\":[\"copy.jpg\"],\"code\":\"PARTIAL\"");
        std::process::exit(1);
    }
    emit("ok", ",\"files\":[\"copy.jpg\"]");
}
