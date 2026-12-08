#!/usr/bin/env python3
"""FCEUX 参考代 L4 重判（#342）。

输入：`shots_fceux/gen1/`（`tools/fceux_capture.py` 产物）+ `shots_rust/`（rust_screenshot）
输出：JSON+Markdown 矩阵（172 格），并给出 `retina`（内窗 224 行）判据说明。

口径（与 #340 规格的差异，必须显式打印）：
- FCEUX 2.2.3 帧缓冲 256×224（无 overscan 8+8 行），Rust/Mesen 256×240；
- 实测两者内容仅差调色板（同帧逐像素在调色板最近邻映射后完全相等），
  因此判据=`把两侧裁到共同可见窗（Rust 行 8..231）后逐像素比`，不做容差、不改白名单。
"""
import argparse, hashlib, json, sys
from pathlib import Path
import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import diff_visual  # noqa: E402


def sha(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def remap(f: np.ndarray, target_colors: set[tuple[int,int,int]]) -> np.ndarray:
    fc = [tuple(c) for c in np.unique(f.reshape(-1, 3), axis=0)]
    out = f.copy()
    for c in fc:
        best = min(target_colors, key=lambda t: sum((int(a)-int(b))**2 for a, b in zip(c, t)))
        if sum((int(a)-int(b))**2 for a, b in zip(c, best)) != 0:
            out[np.all(f == np.array(c), axis=2)] = best
    return out


def judge(rust: Path, ref: Path) -> dict:
    r = np.asarray(Image.open(rust).convert("RGB"), dtype=np.int16)
    e = np.asarray(Image.open(ref).convert("RGB"), dtype=np.int16)
    if r.shape[:2] == (240, 256):
        r = r[8:232]
    elif r.shape[:2] != (224, 256):
        return {"status": "error", "detail": f"rust 尺寸 {r.shape[:2]}"}
    if e.shape[:2] != (224, 256):
        return {"status": "error", "detail": f"ref 尺寸 {e.shape[:2]}"}
    colors = {tuple(int(x) for x in c) for c in np.unique(r.reshape(-1, 3), axis=0)}
    e2 = remap(e, colors)
    mask = np.any(r != e2, axis=2)
    wl = diff_visual.load_whitelist()
    rules = [x for x in wl if Path(rust.name).match(x.get("file", ""))]
    hits = 0
    kept = mask.copy()
    for rule in rules:
        x, y, w, h = rule["rect"]
        sub = np.zeros_like(mask)
        yy0 = max(0, y - 8)
        yy1 = min(224, y + h - 8)
        if yy1 <= yy0:
            continue
        sub[yy0:yy1, max(0, x):min(256, x + w)] = True
        hit = kept & sub
        hits += int(hit.sum())
        kept &= ~sub
    diff = int(kept.sum())
    rows_hit = np.where(kept.any(axis=1))[0]
    diff_rows = [int(rows_hit[0]), int(rows_hit[-1])] if rows_hit.size else None
    # clip band = 可见窗最上/最下各 8 行（紧邻被裁掉的 overscan 16 行）
    clip_band_only = bool(rows_hit.size) and bool((rows_hit < 8).all() or (rows_hit >= 224 - 8).all())
    return {"status": "match" if diff == 0 else "diff", "diff_pixels": diff,
            "whitelist_hits": hits, "total_pixels": int(r.shape[0]*r.shape[1]),
            "diff_rows": diff_rows, "diff_only_clip_band": clip_band_only,
            "window": "rust rows 8..231 vs fceux rows 0..223", "uncompared_rows": 16}


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--ref-dir", default="shots_fceux/gen1")
    ap.add_argument("--out", default=None,
                    help="输出矩阵路径；默认 <ref-dir>/matrix.json（不再回写 gen1 基线）")
    ap.add_argument("--generation", default=None,
                    help="代际标识（默认取 --ref-dir 的目录名，如 gen4）")
    ap.add_argument("--md", action="store_true", help="同时写人读矩阵（默认只写 JSON）")
    ap.epilog = ("FCEUX 腿口径（PMO #342 裁定②）：FCEUX 2.2.3 输出 256x224，Rust/Mesen 256x240；"
                 "比较窗取共同可见区（Rust 行 8..231 对 FCEUX 行 0..223，共 224 行），调色板做确定性最近邻映射。"
                 "这是几何/颜色口径，不是容差、不是白名单。被裁掉的 16 行（Rust 行 0..7、232..239）不参与比较，"
                 "矩阵以 uncompared_rows=16 明示；若差异像素全部落在可见窗上下各 8 行的 clip band，"
                 "标 diff_only_clip_band=true 并以 diff 计，不算 match。")
    a = ap.parse_args()
    refdir = Path(a.ref_dir)
    rows = []
    total_cells = match = diff = blocked = 0
    for case_dir in sorted((ROOT / "cases").glob("case-*.txt")):
        name = case_dir.stem
        prov = refdir / f"{name}.l4prov.json"
        if not prov.is_file():
            print(f"[blocked] {name}: 无 l4prov")
            blocked += 1
            continue
        meta = json.loads(prov.read_text())
        cells = []
        for fn, h in meta["artifacts"].items():
            total_cells += 1
            ref = refdir / fn
            rust = ROOT / "shots_rust" / fn
            if not rel_ok(ref) or not rust.is_file():
                cells.append({"file": fn, "status": "blocked", "reason": "缺图"})
                blocked += 1
                continue
            res = judge(rust, ref)
            import re as _re
            m = _re.match(r"(.+)_f(\d{5})_(.+)\.png$", fn)
            if not m:
                cells.append({"file": fn, "status": "error", "detail": "文件名不合规"})
                continue
            res.update({"file": fn, "tag": m.group(3),
                        "frame": int(m.group(2)),
                        "ref_sha256": h})
            if res["status"] == "match":
                match += 1
            elif res["status"] == "diff":
                diff += 1
            cells.append(res)
        rows.append({"case": name, "prov": meta, "cells": cells})
    gen = a.generation or refdir.name
    out = {"schema": f"l4-fceux-{gen}", "generation": gen, "judge": "inner224-palette-remap",
           "note": "FCEUX 256x224 vs Rust 240 裁行8..231；调色板最近邻映射；无容差",
           "rows": rows, "summary": {"cells": total_cells, "match": match, "diff": diff, "blocked": blocked}}
    outp = Path(a.out) if a.out else refdir / "matrix.json"
    outp.parent.mkdir(parents=True, exist_ok=True)
    outp.write_text(json.dumps(out, ensure_ascii=False, indent=2), encoding="utf-8")
    if a.md:
        md = [f"# L4 FCEUX 重判（visible-224 口径）", "", f"- cells={total_cells} match={match} diff={diff} blocked={blocked}"]
        for r in rows:
            md.append(f"\n## {r['case']}")
            for c in r["cells"]:
                md.append(f"- f{c.get('frame')} {c.get('tag')}: {c['status']} diff_px={c.get('diff_pixels','-')} wl={c.get('whitelist_hits','-')}")
        Path(outp.with_suffix(".md")).write_text("\n".join(md), encoding="utf-8")
    print(json.dumps(out["summary"]))
    return 0


def rel_ok(p: Path) -> bool:
    return p.is_file()


if __name__ == "__main__":
    raise SystemExit(main())
