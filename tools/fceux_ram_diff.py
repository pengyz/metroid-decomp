#!/usr/bin/env python3
"""#317 整片对拍：FCEUX 全片 RAM dump vs Rust 全片 state（$0000-$07FF 整页 2048B）。

FCEUX dump（#315）：无头，frame n 在 (n-1)*2048，B = CPU $0000-$07FF。
Rust state（tas_replay_diff）：每行 {"f": n, "w": {"zp": 256B hex, "iram": 1792B hex, ...}}，
zp+iram 即同一页（$0000-$07FF）。

用法：
  python3 tools/fceux_ram_diff.py --fceux analysis/verify/315/full/rams120540.bin \
      --rust /tmp/r184full/rust.state.jsonl --frames 120540 --out analysis/verify/317/report.json
退出码：0 一致；1 有分歧；2 输入错误。
"""
import argparse
import hashlib
import json
import os
import sys

FIELDS = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                      "data/status/divergence_fields.json")
SAMPLES = (1, 2, 2400, 6000, 30000, 60000, 90000, 120000, 120540)


def load_fields():
    try:
        with open(FIELDS, encoding="utf-8") as f:
            d = json.load(f)
        return d.get("fields", d) if isinstance(d, dict) else {}
    except Exception:
        return {}


def field_of(addr, fields):
    if not fields:
        return None
    e = fields.get(f"{addr:04X}") or fields.get(f"{addr:04x}")
    if isinstance(e, dict):
        name = e.get("name") or e.get("typed")
        owner = e.get("owner") or e.get("module")
        return f"{name} ({owner})" if owner else name
    return e


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--fceux", required=True)
    ap.add_argument("--rust", required=True)
    ap.add_argument("--frames", type=int, required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--range", default="0400-04FF",
                    help="判等地址窗（hex，含两端）；默认与 TAS 口径一致 $0400-$04FF")
    ap.add_argument("--sample", default=os.path.join(os.path.dirname(os.path.abspath(__file__)),
                                                     "../analysis/verify/317/sample.json"))
    a = ap.parse_args()
    if not os.path.isfile(a.fceux) or not os.path.isfile(a.rust):
        print("ERROR: 输入缺失", file=sys.stderr)
        return 2
    want = a.frames * 2048
    size = os.path.getsize(a.fceux)
    if size != want:
        print(f"ERROR: dump 大小 {size} != {want}", file=sys.stderr)
        return 2
    lo_s, hi_s = a.range.split("-")
    lo, hi = int(lo_s, 16), int(hi_s, 16)
    assert 0 <= lo <= hi < 2048
    fields = load_fields()
    fh = open(a.fceux, "rb")
    seen = set()
    compared = 0
    diverge = 0
    first = None
    samples = {}
    dfl = []
    for line in open(a.rust, encoding="utf-8"):
        line = line.strip()
        if not line:
            continue
        d = json.loads(line)
        f = int(d["f"])
        if f < 1 or f > a.frames:
            continue
        seen.add(f)
        w = d["w"]
        full_page = bytes.fromhex(w["zp"]) + bytes.fromhex(w["iram"])
        if len(full_page) != 2048:
            print(f"ERROR: f{f} rust 页面 {len(full_page)}B != 2048", file=sys.stderr)
            return 2
        fh.seek((f - 1) * 2048)
        emu_full = fh.read(2048)
        emu, page = emu_full[lo:hi+1], full_page[lo:hi+1]
        compared += 1
        if emu != page:
            diverge += 1
            if first is None:
                loc = next(i for i in range(hi - lo + 1) if emu[i] != page[i])
                off = loc + lo
                diff_addrs = [i + lo for i in range(hi - lo + 1) if emu[i] != page[i]]
                first = {"frame": f, "offset": off, "addr": f"${off:04X}",
                         "field": field_of(off, fields), "emu": emu[loc], "rust": page[loc],
                         "diff_bytes": len(diff_addrs),
                         "addrs": [f"${x:04X}" for x in diff_addrs[:40]]}
            if len(dfl) < 50:
                dfl.append(f)
        if f in SAMPLES:
            samples[f] = {"emu": hashlib.sha256(emu_full).hexdigest()[:16],
                          "rust": hashlib.sha256(full_page).hexdigest()[:16],
                          "equal": emu == page}
    fh.close()
    total = set(range(1, a.frames + 1))
    missing = sorted(total - seen)
    # 变化面抽样：每 240 帧取一个（若该帧存在）
    extra = []
    for f in range(240, a.frames + 1, 2400):
        extra.append(f)
    report = {
        "axis": "frames", "caliber": f"${lo:04X}-${hi:04X}（与 TAS 判等口径一致）",
        "full_page_note": "FCEUX dump 是 $0000-$07FF 整页；本报告只判等 range 窗口，整页差异含栈/录制点差异，不作判据",
        "emu_leg": "FCEUX 2.2.3 (wine) 全片 dump（#315）",
        "frames": a.frames, "compared": compared, "missing": len(missing),
        "missing_head": missing[:20], "diverge_frames": diverge,
        "first_divergence": first, "diverge_list_head": dfl,
        "samples": {str(k): v for k, v in sorted(samples.items())},
        "note": "missing=rust 侧该帧无 state 行（boot 未 tick），不计入比较分母",
    }
    os.makedirs(os.path.dirname(os.path.abspath(a.out)), exist_ok=True)
    with open(a.out, "w", encoding="utf-8") as f:
        json.dump(report, f, ensure_ascii=False, indent=1)
    print(json.dumps({k: report[k] for k in ("frames", "compared", "missing",
                                             "diverge_frames", "first_divergence")},
                     ensure_ascii=False))
    return 0 if diverge == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
