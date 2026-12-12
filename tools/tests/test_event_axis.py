import json, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import event_axis as E


def frame(area, face=b"\x00" * 256):
    b = bytearray(b"\x00" * 2048)
    b[0x74] = area
    b[0x0400:0x0500] = face
    return bytes(b)


def rela(zp74, ir_face):
    return {"f": 1, "w": {"zp": ("00" * 0x74) + f"{zp74:02x}" + ("00" * (256 - 0x75)),
                          "iram": ("00" * (0x400 - 0x100)) + ir_face.hex()}}


def test_skip_when_rust_missing():
    rams = {1: frame(0, b"\x01" * 256), 2: frame(0, b"\x01" * 256)}
    rust = {1: rela(0, b"\x01" * 256)}
    seg = E.segments_from_rams(rams, 1, 2)[0]
    r = E.compare_segment(seg, rams, {}, rust, False)
    assert r["compared"] == 1 and r["skipped"] == 1 and r["skip_reasons"]["no_rust"] == 1


def test_missing_key_is_skipped():
    rams = {1: frame(0), 2: frame(0)}
    rust = {1: {"f": 1, "w": {"zp": "00", "iram": "00"}}}
    seg = E.segments_from_rams(rams, 1, 2)[0]
    r = E.compare_segment(seg, rams, {}, rust, False)
    assert r["compared"] == 0 and r["skip_reasons"]["no_key"] == 1 and r["skip_reasons"]["no_rust"] == 1


def test_segments_split_on_area_change():
    rams = {1: frame(0), 2: frame(0), 3: frame(0x11), 4: frame(0x11)}
    segs = E.segments_from_rams(rams, 1, 4)
    assert [(s["start"], s["end"], s["key"]) for s in segs] == [(1, 2, 0), (3, 4, 0x11)]


def test_divergence_attributed_to_segment():
    rams = {1: frame(0, b"\x00" * 256), 2: frame(0, b"\x00" * 256)}
    rust = {1: rela(0, b"\x00" * 256), 2: rela(0, b"\x01" * 256)}
    seg = E.segments_from_rams(rams, 1, 2)[0]
    r = E.compare_segment(seg, rams, {}, rust, False)
    assert r["compared"] == 2 and r["diverge"] == 1 and r["first_diverge"]["f"] == 2
    assert r["first_diverge"]["bytes"] == 256


def test_overlapping_segments_rejected():
    try:
        E.validate_segments([{"segment": 1, "start": 1, "end": 10, "key": 0},
                             {"segment": 2, "start": 10, "end": 20, "key": 0}])
    except ValueError as e:
        assert "overlaps" in str(e)
    else:
        raise AssertionError("overlapping segments not rejected")


def test_builtin_spec_clips_to_window():
    segs = E.spec_segments(28, 600)
    assert [(s["segment"], s["start"], s["end"], s["key"]) for s in segs] == [(2, 28, 600, 0)]


def test_profile_windows_overlap_absorb_union(tmp_path):
    """#538：两个重叠 window 规则的吸收集取并集，不重复计数，且每帧都进 skip 原因。"""
    import event_axis as ea
    prof = {"name": "overlap", "rules": [
        {"category": "boot_prefix", "window": {"start": 10, "end": 20}, "evidence": "t"},
        {"category": "crawler_move_gate_phase", "window": {"start": 15, "end": 25}, "evidence": "t"},
    ]}
    p = tmp_path / "p.json"
    p.write_text(json.dumps(prof), encoding="utf-8")
    iram = bytearray(0x700)
    face_lo = 0x400 - 0x100
    rams, rust = {}, {}
    for f in (12, 18, 22):
        face = bytearray(256)
        face[0] = 0x11
        ram = bytearray(2048)
        ram[0x400:0x500] = face
        ram[0x74] = 0
        rams[f] = bytes(ram)
        ir = bytearray(iram)
        rface = bytearray(face)
        rface[0] = 0x22  # Rust 侧不同 ⇒ 该帧有 1B 差异
        ir[face_lo:face_lo + 256] = rface
        rust[f] = {"w": {"iram": ir.hex(), "zp": "00" * 256}}
    skip, meta = ea._load_profile_absorb(str(p), rams, rust)
    assert set(skip) == {12, 18, 22}
    assert meta["absorbed"] == 3
    assert sum(meta["by_category"].values()) == 3
