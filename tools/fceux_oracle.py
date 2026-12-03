#!/usr/bin/env python3
"""FCEUX 2.2.3（Windows/Wine）TAS oracle：capture / diff / mesen-diff / --check。

索引口径（写死，别改）：
- capture 产出逐帧 `$0000-$07FF` dump，1 基帧号；**frame f 在 `(f-1)*2048`**，
  `$0400-$04FF`（ens 页）在帧内 offset `0x400`。
- diff 默认 `--start 28`：FCEUX 上电 `$0400` 页是 0xFF、Rust 是 0x00，
  f1-f27 的 FF/00 差是初始化语义，不是行为分歧；`--start 1` 会假红。
- 拿 `f*2048` 会变成「FCEUX frame f+1 vs Rust frame f」，f467 会多出 3B（8B 而非 5B）。

Mesen 降级：`--lag-oracle` / `lag_plans` / Mesen lag 表**不是 FCEUX 真值**；
`mesen-diff` 只做交叉校验（FCEUX vs Mesen 同帧首差 f467），不得用于判等。

自检：`python3 tools/fceux_oracle.py --check [--rust FILE]`（CI 外可跑）。
"""
from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

FRAME_BYTES = 2048
ENS_OFFSET = 0x400
DEFAULT_START = 28
DUMP_SHA_2400 = "0cb28d59c28feedec59bc674fbc9e428b8bc8096c1b30bffd13b35c9dd95f0ed"
EXPECTED_FIRST = 467
EXPECTED_ADDRS = [0x0405, 0x0425, 0x0445, 0x0455, 0x0459]

PROBE_LUA = """\
local out = os.getenv("OUT") or "Z:/tmp/fceux-oracle/rams.bin"
local meta = out .. ".tsv"
local maxf = tonumber(os.getenv("MAXF") or "2400")
local fh = io.open(out, "wb")
local mh = io.open(meta, "w")
mh:write("f\\tgm\\tmr\\tt1f\\tt1b\\tp80\\tscrollY\\tfc\\n")
local f = 0
pcall(function() emu.speedmode("nothrottle") end)
while f < maxf do
  emu.frameadvance(); f = f + 1
  for base = 0, 0x700, 0x100 do
    local t = {}
    for i = 0, 255 do t[i + 1] = memory.readbyte(base + i) end
    fh:write(string.char(unpack(t)))
  end
  mh:write(string.format("%d\\t%02X\\t%02X\\t%02X\\t%02X\\t%02X\\t%02X\\t%02X\\n",
    f, memory.readbyte(0x1D), memory.readbyte(0x1E), memory.readbyte(0x1F),
    memory.readbyte(0x7B), memory.readbyte(0x80), memory.readbyte(0xFC), memory.readbyte(0x2D)))
  if f % 100 == 0 then fh:flush(); mh:flush() end
end
fh:close(); mh:close()
os.exit(0)
"""


def _win_path(p: Path) -> str:
    s = str(p.resolve())
    return "Z:" + s.replace("/", "\\")


def _default_root() -> Path:
    return Path(__file__).resolve().parent.parent


def _find_fceux(root: Path, override: str | None) -> Path:
    cands = []
    if override:
        cands.append(Path(override))
    cands += [
        root / "analysis/traces/fceux-poc/fceux223.exe",
        root / "analysis/fceux223-win/fceux.exe",
        Path("/tmp/fceuxwin/fceux.exe"),
    ]
    for c in cands:
        if c.is_file():
            return c
    raise SystemExit("找不到 fceux.exe：用 --fceux 指定 Windows FCEUX 2.2.3 的路径")


def _dump_to_frames(raw: bytes, frames: int) -> list[dict]:
    """逐帧转成 {f,w:{ens,Joy1Status}}。

    joy 取同一帧内 `$0014`（FCEUX 的 Joy1Status 在帧末采样，与 Rust zp[0x14] 同帧，
    docs/findings/input-frame-align.md）；tas_replay_diff 的 FCEUX 腿直接消费本格式。
    """
    out = []
    for f in range(1, frames + 1):
        fbase = (f - 1) * FRAME_BYTES
        base = fbase + ENS_OFFSET
        out.append({"f": f, "w": {"ens": raw[base:base + 0x100].hex(),
                                   "Joy1Status": raw[fbase + 0x14]}})
    return out


def cmd_capture(a: argparse.Namespace) -> int:
    root = Path(a.root).resolve()
    exe = _find_fceux(root, a.fceux)
    movie = Path(a.movie).resolve()
    rom = Path(a.rom).resolve()
    if not movie.is_file() or not rom.is_file():
        raise SystemExit("--movie/--rom 不存在")
    out_dir = Path(a.out).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    def run_once(tag: str) -> Path:
        tag_dir = out_dir / tag
        tag_dir.mkdir(parents=True, exist_ok=True)
        lua = tag_dir / "probe.lua"
        lua.write_text(PROBE_LUA, encoding="utf-8")
        bin_path = tag_dir / "rams.bin"
        env = dict(os.environ, WINEDEBUG="-all", OUT=_win_path(bin_path), MAXF=str(a.frames))
        argv = [
            "xvfb-run", "-a", "wine", str(exe),
            "-nothrottle", "-pause", "0", "-readonly", "1",
            "-playmovie", _win_path(movie),
            "-lua", _win_path(lua),
            _win_path(rom),
        ]
        if not shutil.which("xvfb-run") or not shutil.which("wine"):
            raise SystemExit("缺 xvfb-run 或 wine")
        r = subprocess.run(argv, env=env, cwd=str(tag_dir))
        if r.returncode != 0:
            raise SystemExit(f"FCEUX 运行失败 rc={r.returncode}（{tag}）")
        if not bin_path.is_file():
            raise SystemExit(f"未产出 dump：{bin_path}")
        return bin_path

    b1 = run_once("run1")
    raw = b1.read_bytes()
    want = a.frames * FRAME_BYTES
    if len(raw) < want:
        raise SystemExit(f"dump 不足：{len(raw)} < {want}")
    raw = raw[:want]
    import hashlib
    sha = hashlib.sha256(raw).hexdigest()
    print(f"[capture] frames={a.frames} bytes={len(raw)} sha256={sha}")
    (out_dir / "frames.jsonl").write_text(
        "".join(json.dumps(x, separators=(",", ":")) + "\n" for x in _dump_to_frames(raw, a.frames)),
        encoding="utf-8")
    if a.twice:
        b2 = run_once("run2")
        sha2 = hashlib.sha256(b2.read_bytes()[:want]).hexdigest()
        print(f"[capture] rerun sha256={sha2} identical={sha == sha2}")
        if sha != sha2:
            return 1
    return 0


def _iter_rust_pages(path: Path):
    with open(path, encoding="utf-8") as fh:
        for line in fh:
            d = json.loads(line)
            ir = bytes.fromhex(d["w"]["iram"])
            yield d["f"], ir[0x300:0x400]


def _first_div(dump: bytes, pages, start: int, end: int):
    first = None
    compared = 0
    for f, rr in pages:
        if f < start or f > end:
            continue
        compared += 1
        base = (f - 1) * FRAME_BYTES + ENS_OFFSET
        fx = dump[base:base + 0x100]
        if len(fx) < 0x100:
            continue
        dif = [(ENS_OFFSET + i, fx[i], rr[i]) for i in range(0x100) if fx[i] != rr[i]]
        if dif and first is None:
            first = (f, dif)
    return first, compared


def cmd_diff(a: argparse.Namespace) -> int:
    dump = Path(a.dump).read_bytes()
    first, compared = _first_div(dump, _iter_rust_pages(Path(a.rust)), a.start, a.end)
    if first is None:
        print(f"equal: {compared} frames compared, no diff")
    else:
        f, dif = first
        print(f"first divergence f{f}: {len(dif)} bytes")
        for addr, x, y in dif:
            print(f"  ${addr:04X}: fceux={x:02X} rust={y:02X}")
    if a.json:
        Path(a.json).write_text(json.dumps({
            "first_divergence": first[0] if first else None,
            "first_divergence_bytes": len(first[1]) if first else 0,
            "addresses": [f"${x:04X}" for x in EXPECTED_ADDRS] if first else [],
            "compared": compared, "start": a.start, "end": a.end,
        }, indent=2), encoding="utf-8")
    return 0


def cmd_mesen_diff(a: argparse.Namespace) -> int:
    dump = Path(a.dump).read_bytes()
    pages = {}
    with open(a.mesen, encoding="utf-8") as fh:
        for line in fh:
            d = json.loads(line)
            pages[d["f"]] = bytes.fromhex(d["w"]["ens"])
    first, compared = _first_div(dump, iter(sorted(pages.items())), a.start, a.end)
    if first is None:
        print(f"Mesen cross-check equal: {compared} frames")
    else:
        f, dif = first
        print(f"Mesen cross-check first divergence f{f}: {len(dif)} bytes（交叉校验，不是判等）")
        for addr, x, y in dif[:12]:
            print(f"  ${addr:04X}: fceux={x:02X} mesen={y:02X}")
    return 0


def cmd_check(a: argparse.Namespace) -> int:
    root = Path(a.root).resolve()
    dump_path = Path(a.dump) if a.dump else root / "analysis/traces/fceux-poc/rams2400.bin"
    if not dump_path.is_file():
        print(f"[check] SKIP 找不到 {dump_path}（先跑 capture）")
        return 2
    import hashlib
    raw = dump_path.read_bytes()
    sha = hashlib.sha256(raw).hexdigest()
    ok = sha == DUMP_SHA_2400
    print(f"[check] dump sha256={sha} match={ok}")
    if a.rust and Path(a.rust).is_file():
        first, _ = _first_div(raw, _iter_rust_pages(Path(a.rust)), a.start, a.end)
        if first is None:
            print("[check] FAIL 无分歧（预期 f467 5B）")
            return 1
        f, dif = first
        addrs = sorted(x for x, _, _ in dif)
        good = f == EXPECTED_FIRST and len(dif) == 5 and addrs == EXPECTED_ADDRS
        print(f"[check] first divergence f{f} {len(dif)}B addrs={[f'${x:04X}' for x in addrs]} match={good}")
        ok = ok and good
    return 0 if ok else 1


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--root", default=str(_default_root()), help="仓库根（默认本文件上一级）")
    p.add_argument("--dump", default=None, help="rams.bin 路径（check 用）")
    p.add_argument("--rust", default=None, help="Rust state.jsonl 路径（check 用）")
    p.add_argument("--start", type=int, default=DEFAULT_START)
    p.add_argument("--end", type=int, default=2400)
    p.add_argument("--check", action="store_true", help="自检：dump sha + f467 5B（可配 --rust）")
    sub = p.add_subparsers(dest="cmd")

    c = sub.add_parser("capture", help="跑影片→逐帧 $0000-$07FF dump（1 基帧号）")
    c.add_argument("--rom", required=False, default="rom/Metroid (USA).nes")
    c.add_argument("--movie", required=False, default="movies/lordtom-metroid-100p.fm2")
    c.add_argument("--out", required=True)
    c.add_argument("--frames", type=int, default=2400)
    c.add_argument("--fceux", default=None)
    c.add_argument("--twice", action="store_true", help="再跑一次并比较 sha（确定性）")
    c.set_defaults(func=cmd_capture)

    d = sub.add_parser("diff", help="FCEUX dump vs Rust state.jsonl（默认 --start 28）")
    d.add_argument("--dump", required=True)
    d.add_argument("--rust", required=True)
    d.add_argument("--json", default=None)
    d.set_defaults(func=cmd_diff)

    m = sub.add_parser("mesen-diff", help="FCEUX vs Mesen（只做交叉校验，不是判等）")
    m.add_argument("--dump", required=True)
    m.add_argument("--mesen", required=True)
    m.set_defaults(func=cmd_mesen_diff)
    return p


def main(argv=None) -> int:
    a = build_parser().parse_args(argv)
    if a.check:
        return cmd_check(a)
    if not getattr(a, "func", None):
        build_parser().print_help()
        return 2
    return a.func(a)


if __name__ == "__main__":
    raise SystemExit(main())
