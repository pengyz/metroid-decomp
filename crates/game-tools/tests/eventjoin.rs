// 双端事件 join 的输入契约与输出契约。
use std::io::Write;

#[path = "../src/eventjoin.rs"]
mod eventjoin;

fn tmp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("gt-eventjoin-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    let mut f = std::fs::File::create(&p).unwrap();
    f.write_all(bytes).unwrap();
    p
}

#[test]
fn joins_both_sides_and_counts_hits() {
    let csv = tmp(
        "emu.csv",
        b"frame,kind,pc,addr,value\n467,exec,62277,62277,0\n468,exec,62277,62277,1\n",
    );
    let trace = tmp(
        "rust.jsonl",
        br#"{"f":467,"f345":1,"slots":[{"data05":16},{"data05":26}]}
{"f":468,"f345":1,"slots":[{"data05":80},{"data05":66}]}
"#,
    );
    let emu = eventjoin::read_events_csv(&csv).unwrap();
    let rust = eventjoin::read_rust_trace(&trace).unwrap();
    let st = eventjoin::stats(&emu, 0xF345).unwrap();
    assert_eq!((st.count, st.first, st.last), (1, 468, 468));
    assert_eq!(eventjoin::stats(&rust, 0xF345).unwrap().count, 2);
    assert_eq!(eventjoin::stats(&rust, 0xF345).unwrap().first, 467);
    assert_eq!(eventjoin::stats(&rust, 0x0405).unwrap().last_value, 80);
    assert_eq!(eventjoin::slot_of(0x0415), Some(1));
    let joined = eventjoin::join_by_frame(&emu, &rust, 0xF345);
    assert_eq!(joined[0], (467, Some(0), Some(1)));
}

#[test]
fn missing_column_fails_with_line_number() {
    let p = tmp("bad.csv", b"frame,kind,pc,addr,value\n467,exec,62277,62277\n");
    let e = eventjoin::read_events_csv(&p).unwrap_err();
    assert_eq!(e.line, 2);
    assert!(e.message.contains("列数"));
}

#[test]
fn out_of_order_frames_fail() {
    let p = tmp(
        "order.csv",
        b"frame,kind,pc,addr,value\n470,exec,62277,62277,1\n468,exec,62277,62277,1\n",
    );
    let e = eventjoin::read_events_csv(&p).unwrap_err();
    assert!(e.message.contains("乱序"));
}

#[test]
fn unknown_rust_line_fails() {
    let p = tmp("bad.jsonl", br#"{"f":1,"x":2}"#);
    let e = eventjoin::read_rust_trace(&p).unwrap_err();
    assert!(e.message.contains("未识别"));
}

#[test]
fn cli_returns_one_when_any_row_mismatches() {
    let csv = tmp(
        "emu-mis.csv",
        b"frame,kind,pc,addr,value\n468,write,0,1033,64\n",
    );
    let trace = tmp("rust-mis.jsonl", br#"{"f":468,"slots":[{"data05":0}]}"#);
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_event-join"))
        .args([
            "--fceux-events",
            csv.to_str().unwrap(),
            "--rust-trace",
            trace.to_str().unwrap(),
            "--from",
            "468",
            "--to",
            "468",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
}
