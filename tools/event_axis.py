#!/usr/bin/env python3
"""#534 事件轴工具（首版）：按 InArea 切段，逐段输出 compared/diverge/首分歧。

口径：
- 段键 = InArea ($74)，取自 FCEUX 整帧 dump（`rams.bin`，每帧 2048 字节，第 f 帧=第 f-1 个块）。
- 判等面 = `$0400-$04FF` 256 字节；emu 面取整帧 dump 的 `$0400-$04FF`
  （也接受 `--emu-frames` 的 frames.jsonl `w.ens`，两者不一致即报错）。
- Rust 面 = `rust.state.jsonl` 的 `w.iram`（覆盖 `$0100-$07FF`，字节索引 `(addr-0x100)*2` 起两位 hex）。
- 缺一侧帧 / 缺 InArea 键 ⇒ 该帧进 `skipped`（带原因），不计 compared，也不静默计 0。
- 首版不做相位段/吸收窗跳过（#534 缩卡：第二版另卡）。
"""
from __future__ import annotations
import argparse, csv, json, sys
from pathlib import Path

FACE_LO, FACE_HI = 0x0400, 0x04FF
IN_AREA = 0x74
FRAME_BYTES = 2048

# #527 docs/spec/event-segments.md §2：整片 10 段骨架（InArea 变化，非门/载房）
SPEC_SEGMENTS = [
    (1, 0xFF, 1, 19), (2, 0x00, 20, 31295), (3, 0x11, 31296, 62271), (4, 0x14, 62272, 78016),
    (5, 0x11, 78017, 91781), (6, 0x10, 91782, 91811), (7, 0x00, 91812, 93786),
    (8, 0x12, 93787, 106558), (9, 0x10, 106559, 112655), (10, 0x13, 112656, 120540),
]


def validate_segments(segs: list[dict]) -> None:
    prev_end = None
    for s in segs:
        if s["start"] > s["end"]:
            raise ValueError(f"segment {s['segment']} start>end")
        if prev_end is not None and s["start"] <= prev_end:
            raise ValueError(f"segment {s['segment']} overlaps previous (start {s['start']} <= {prev_end})")
        prev_end = s["end"]


def spec_segments(start: int, end: int) -> list[dict]:
    out = []
    for num, area, s, e in SPEC_SEGMENTS:
        lo, hi = max(s, start), min(e, end)
        if lo <= hi:
            out.append({"segment": num, "start": lo, "end": hi, "key": area})
    validate_segments(out)
    return out


def hex_to_bytes(h: str) -> bytes:
    return bytes.fromhex(h.strip())


def rust_face(obj: dict, f: int) -> bytes | None:
    w = obj.get("w") or {}
    ir = w.get("iram")
    if not isinstance(ir, str) or len(ir) < (FACE_HI - 0x100 + 1) * 2:
        return None
    lo = (FACE_LO - 0x100) * 2
    hi = (FACE_HI - 0x100 + 1) * 2
    return hex_to_bytes(ir[lo:hi])


def rust_in_area(obj: dict) -> int | None:
    zp = (obj.get("w") or {}).get("zp")
    if not isinstance(zp, str) or len(zp) < (IN_AREA + 1) * 2:
        return None
    return int(zp[IN_AREA * 2:IN_AREA * 2 + 2], 16)


def emu_face_from_rams(frame: bytes) -> bytes | None:
    if len(frame) < FACE_HI + 1:
        return None
    return frame[FACE_LO:FACE_HI + 1]


def load_rams(path: Path) -> dict[int, bytes]:
    data = path.read_bytes()
    n = len(data) // FRAME_BYTES
    return {i + 1: data[i * FRAME_BYTES:(i + 1) * FRAME_BYTES] for i in range(n)}


def load_emu_frames(path: Path) -> dict[int, bytes]:
    out = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        o = json.loads(line)
        ens = (o.get("w") or {}).get("ens")
        if isinstance(ens, str) and len(ens) >= 512:
            out[int(o["f"])] = hex_to_bytes(ens[:512])
    return out


def load_rust_states(path: Path) -> dict[int, dict]:
    out = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.strip():
            o = json.loads(line)
            out[int(o["f"])] = o
    return out


def segments_from_rams(rams: dict[int, bytes], start: int, end: int) -> list[dict]:
    segs = []
    cur = None
    for f in range(start, end + 1):
        frame = rams.get(f)
        area = frame[IN_AREA] if frame is not None and len(frame) > IN_AREA else None
        if cur is None or area != cur["key"] or area is None:
            if cur is not None:
                segs.append(cur)
            cur = {"segment": len(segs) + 1, "start": f, "end": f, "key": area}
        else:
            cur["end"] = f
    if cur is not None:
        segs.append(cur)
    return segs


def _load_profile_absorb(profile_path: str, rams: dict[int, bytes],
                         rust_rows: dict[int, dict]) -> tuple[dict[int, str], dict]:
    """#538：按 profile JSON 算吸收集；判定复用 tas_replay_diff 的同一函数（不重写谓词）。"""
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import tas_replay_diff as trd
    prof = json.loads(Path(profile_path).read_text(encoding="utf-8"))
    emu: dict[int, dict] = {}
    rust: dict[int, dict] = {}
    for f, fr in rams.items():
        if len(fr) >= FACE_HI + 1:
            emu[f] = {"range": fr[FACE_LO:FACE_HI + 1]}
    for f, obj in rust_rows.items():
        face = rust_face(obj, f)
        if face is None:
            continue
        w = obj.get("w") or {}
        wr = w.get("wram")
        ex = None
        if isinstance(wr, str) and len(wr) >= (0x6BF4 - 0x6000) * 2:
            wb = bytes.fromhex(wr)
            ex = wb[0x6AF4 - 0x6000:0x6BF4 - 0x6000]
        rust[f] = {"range": face, "extras": ex}
    per = []
    for f in sorted(set(emu) & set(rust)):
        diffs = [(FACE_LO + i, eb, rb) for i, (eb, rb)
                 in enumerate(zip(emu[f]["range"], rust[f]["range"])) if eb != rb]
        per.append({"frame": f, "equal": not diffs, "diff_bytes": len(diffs), "_bytes": diffs})
    entries, absorbed = trd._profile_absorb(per, prof, emu, rust)
    frame_cat: dict[int, str] = {}
    for en in entries:
        frame_cat[en["frame"]] = en["category"]
    by_cat: dict[str, int] = {}
    for c in frame_cat.values():
        by_cat[c] = by_cat.get(c, 0) + 1
    meta = {"name": prof.get("name"), "rules": len(prof.get("rules", [])),
            "absorbed": len(absorbed), "by_category": by_cat,
            "expected_absorbed": prof.get("expected_absorbed")}
    return frame_cat, meta


def compare_segment(seg: dict, rams: dict[int, bytes], emu_frames: dict[int, bytes],
                    rust: dict[int, dict], emu_partial: bool,
                    profile_skip: dict[int, str] | None = None) -> dict:
    skipped = {"no_emu": 0, "no_rust": 0, "no_key": 0, "emu_face_mismatch": 0}
    compared = 0
    diverge = 0
    first = None
    for f in range(seg["start"], seg["end"] + 1):
        ef = rams.get(f)
        e_area = ef[IN_AREA] if ef is not None and len(ef) > IN_AREA else None
        objs = rust.get(f)
        if objs is None:
            skipped["no_rust"] += 1
            continue
        r_area = rust_in_area(objs)
        r_face = rust_face(objs, f)
        if e_area is None or r_area is None or r_face is None:
            skipped["no_key"] += 1
            continue
        face_emu = emu_face_from_rams(ef) if ef is not None else None
        if face_emu is None:
            skipped["no_emu"] += 1
            continue
        if emu_partial:
            fm = emu_frames.get(f)
            if fm is not None and fm[:256] != face_emu[:256]:
                skipped["emu_face_mismatch"] += 1
                continue
        if e_area != r_area:
            skipped["no_key"] += 1
            continue
        if profile_skip and f in profile_skip:
            key = f"profile:{profile_skip[f]}"
            skipped[key] = skipped.get(key, 0) + 1
            continue
        compared += 1
        if face_emu != r_face:
            diverge += 1
            if first is None:
                diff = [f"${0x0400 + i:04X}" for i in range(256) if face_emu[i] != r_face[i]]
                first = {"f": f, "bytes": len(diff), "fields": diff[:10]}
    return {"segment": seg["segment"], "start": seg["start"], "end": seg["end"],
            "key_in_area": seg["key"], "comparable": compared > 0, "compared": compared,
            "diverge": diverge, "first_diverge": first,
            "skipped": sum(skipped.values()), "skip_reasons": skipped}


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--emu-rams", type=Path, required=True, help="FCEUX 整帧 dump（每帧 2048B）")
    ap.add_argument("--emu-frames", type=Path, default=None, help="可选：FCEUX frames.jsonl（w.ens=$0400-$04FF）")
    ap.add_argument("--rust-states", type=Path, required=True, help="rust.state.jsonl")
    ap.add_argument("--start", type=int, default=1)
    ap.add_argument("--end", type=int, default=None)
    ap.add_argument("--segments", choices=["auto", "builtin"], default="auto",
                    help="auto=按 emu rams 的 InArea 变化切; builtin=按 #527 §2 十段骨架（越界/重叠即报错）")
    ap.add_argument("--profile", default=None,
                    help="#538：phase profile 名或路径（吸收集由 profile JSON 驱动，命中帧记 profile:<category>）")
    ap.add_argument("--json", type=Path, default=None)
    ap.add_argument("--csv", type=Path, default=None)
    a = ap.parse_args(argv)
    rams = load_rams(a.emu_rams)
    if not rams:
        print("[event-axis] FAIL: rams 为空", file=sys.stderr); return 2
    end = a.end if a.end is not None else max(rams)
    if end < a.start:
        print("[event-axis] FAIL: end < start", file=sys.stderr); return 2
    emu_frames = load_emu_frames(a.emu_frames) if a.emu_frames else {}
    rust = load_rust_states(a.rust_states)
    if a.segments == "builtin":
        segs = spec_segments(a.start, end)
        for s in segs:
            for f in (s["start"], s["end"]):
                fr = rams.get(f)
                if fr is None or len(fr) <= IN_AREA:
                    print(f"[event-axis] FAIL: builtin 段的帧 {f} 不在 rams", file=sys.stderr); return 2
                if fr[IN_AREA] != s["key"]:
                    print(f"[event-axis] FAIL: builtin 段 S{s['segment']} 端点 f{f} InArea={fr[IN_AREA]:#x} != 表值 {s['key']:#x}", file=sys.stderr); return 2
    else:
        segs = segments_from_rams(rams, a.start, end)
        validate_segments(segs)
    prof_skip, prof_meta = ({}, None)
    if a.profile:
        prof_skip, prof_meta = _load_profile_absorb(a.profile, rams, rust)
    results = [compare_segment(s, rams, emu_frames, rust, bool(emu_frames), prof_skip) for s in segs]
    payload = {"schema": 1, "axis": "event", "key": "InArea($74)", "range": [a.start, end],
               "profile": prof_meta,
               "segments": results,
               "totals": {"segments": len(results), "compared": sum(r["compared"] for r in results),
                          "diverge": sum(r["diverge"] for r in results),
                          "skipped": sum(r["skipped"] for r in results)}}
    if a.json:
        a.json.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    if a.csv:
        with a.csv.open("w", newline="", encoding="utf-8") as fh:
            w = csv.writer(fh)
            w.writerow(["segment", "start", "end", "key_in_area", "comparable", "compared",
                        "diverge", "first_frame", "first_bytes", "skipped", "skip_reasons"])
            for r in results:
                fd = r["first_diverge"] or {}
                w.writerow([r["segment"], r["start"], r["end"], f"0x{r['key_in_area']:02X}" if r["key_in_area"] is not None else "",
                            r["comparable"], r["compared"], r["diverge"], fd.get("f", ""), fd.get("bytes", ""),
                            r["skipped"], json.dumps(r["skip_reasons"], ensure_ascii=False)])
    for r in results:
        fd = r["first_diverge"]
        print(f"S{r['segment']} InArea={r['key_in_area']} [{r['start']},{r['end']}] compared={r['compared']} "
              f"diverge={r['diverge']} first={fd} skipped={r['skipped']} {r['skip_reasons']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
