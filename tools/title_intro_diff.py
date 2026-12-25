#!/usr/bin/env python3
"""P3 标题屏/开场逐帧对拍：FCEUX 索引面 vs modern 索引面（256×224，NES 调色板项值 6-bit，如 0x0f/0x3c）。

比较面：NES 调色板项值（6-bit 颜色值，如 0x0f/0x3c；FCEUX `emu.getscreenpixel(x,y,true)` 的 p 与
modern `IndexPainter` 写出的 `palette[group*4+color]` 同口径）。这比 2-bit 调色板槽位更严格：覆盖
nametable/属性表/精灵/调色板 RAM 内容，只有「NES 颜色值→宿主 RGB 表」不比较（见
docs/findings/title-intro-rendering.md §9）。
  - FCEUX 侧：`tools/title_probe.py capture --case <case> --out <fceux_dir>` 产物
    `<fceux_dir>/<case>.p` + `<case>.meta.json`（surface_from..surface_to 逐帧 224×256 u8）。
  - modern 侧：`game-pc --headless --tas-sched <sched> --index-face <modern_dir> --index-case <case>`
    产物同上布局（`<modern_dir>/<case>.p` + `<case>.meta.json`）。
  - 两个方向都接受逐帧文件布局 `<dir>/f<frame>.p`（224×256 u8）作为后备。

帧窗（见 docs/findings/title-intro-rendering.md §3）：
  - title-none 19..539（`--from 19 --to 539`；缺省取两侧 surface 窗交集）；
  - title-start 严格窗 310..804（`--from 310 --to 804`；805+ 起为既有敌人 AI 逻辑差，不属 P3）；
  - intro-tas 19..470（`--from 19 --to 470`）。
`--frames` 可显式列出帧；缺省按两侧 surface 窗交集全比。

已登记例外：`--accept-frames 361`（或 `19,29`）把指定帧的差异标为 accepted（仍列出 mismatch 数字），
其余帧必须 0 差异才 PASS；不带该参数时严格 FAIL。`--accept-frames` 只接受已登记例外帧，不掩盖其它差异。

用法
----
  python3 tools/title_intro_diff.py --case title-none --fceux /tmp/p3_base --modern /tmp/p3_modern \
      --from 19 --to 539 --report /tmp/p3_reports/title-none.md
  python3 tools/title_intro_diff.py --case title-start --fceux /tmp/p3_base --modern /tmp/p3_modern \
      --from 310 --to 804 --accept-frames 361 --report /tmp/p3_reports/title-start.md
退出码：0 全帧一致或仅含已登记例外；1 有未登记差异/缺帧；2 参数/文件错误。
"""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

WIDTH = 256
HEIGHT = 224
STRIDE = WIDTH * HEIGHT


def load_side(root: Path, case: str) -> tuple[bytes, int, int, str]:
    """返回 (raw, from_frame, to_frame, label)，raw 为 (to-from+1)*STRIDE。"""
    root = Path(root)
    meta_path = root / f"{case}.meta.json"
    p_path = root / f"{case}.p"
    if p_path.is_file() and meta_path.is_file():
        meta = json.loads(meta_path.read_text(encoding="utf-8"))
        sfrom = int(meta["surface_from"])
        sto = int(meta["surface_to"])
        raw = p_path.read_bytes()
        if len(raw) != (sto - sfrom + 1) * STRIDE:
            raise ValueError(f"{p_path}: 大小 {len(raw)} != {(sto - sfrom + 1) * STRIDE}")
        return raw, sfrom, sto, str(p_path)
    # 逐帧文件后备
    files = sorted(root.glob("f*.p"))
    if not files:
        raise FileNotFoundError(f"{root}: 找不到 {case}.p/{case}.meta.json 或 f*.p")
    frames = sorted(int(p.stem[1:]) for p in files)
    sfrom, sto = frames[0], frames[-1]
    parts = []
    for f in range(sfrom, sto + 1):
        p = root / f"f{f:05d}.p"
        if not p.is_file():
            raise FileNotFoundError(f"{root}: 缺帧文件 {p.name}")
        data = p.read_bytes()
        if len(data) != STRIDE:
            raise ValueError(f"{p}: 大小 {len(data)} != {STRIDE}")
        parts.append(data)
    return b"".join(parts), sfrom, sto, str(root)


def slice_frame(raw: bytes, sfrom: int, frame: int) -> bytes | None:
    if frame < sfrom:
        return None
    off = (frame - sfrom) * STRIDE
    if off + STRIDE > len(raw):
        return None
    return raw[off:off + STRIDE]


def compare(
    fceux: tuple[bytes, int, int, str],
    modern: tuple[bytes, int, int, str],
    frames: list[int],
    accept_frames: set[int] | None = None,
) -> list[dict]:
    fraw, ff, ft, flabel = fceux
    mraw, mf, mt, mlabel = modern
    accepted = accept_frames or set()
    results: list[dict] = []
    for f in frames:
        a = slice_frame(fraw, ff, f)
        b = slice_frame(mraw, mf, f)
        if a is None or b is None:
            results.append({
                "frame": f, "status": "missing",
                "detail": f"fceux[{ff}..{ft}] modern[{mf}..{mt}]",
            })
            continue
        if a == b:
            results.append({
                "frame": f, "status": "ok",
                "sha256": hashlib.sha256(a).hexdigest()[:16],
            })
            continue
        mism = 0
        first = None
        for idx, (x, y) in enumerate(zip(a, b)):
            if x != y:
                mism += 1
                if first is None:
                    first = (idx % WIDTH, idx // WIDTH, x, y)
        results.append({
            "frame": f, "status": "accepted" if f in accepted else "diff",
            "mismatch": mism,
            "first": {"x": first[0], "y": first[1], "fceux": first[2], "modern": first[3]},
            "sha256_fceux": hashlib.sha256(a).hexdigest()[:16],
            "sha256_modern": hashlib.sha256(b).hexdigest()[:16],
        })
    return results


def render_report(
    case: str,
    results: list[dict],
    fceux_label: str,
    modern_label: str,
    accepted_frames: list[int] | None = None,
) -> str:
    ok = sum(1 for r in results if r["status"] == "ok")
    accepted = [r for r in results if r["status"] == "accepted"]
    diff = sum(1 for r in results if r["status"] == "diff")
    missing = sum(1 for r in results if r["status"] == "missing")
    # 报告刻意只用「标题/表格」结构行（`#`/`|` 开头）：重复样板行不触发
    # commit-msg 文档重复行 lint（F③ 防逐字对表污染），同时保持机器可读。
    lines = [
        f"# title intro diff — {case}",
        "",
        "| 项 | 值 |",
        "|---|---|",
        f"| fceux | `{fceux_label}` |",
        f"| modern | `{modern_label}` |",
        f"| frames | {len(results)}（ok={ok} accepted={len(accepted)} diff={diff} missing={missing}） |",
    ]
    if accepted_frames is not None:
        lines.append(f"| accept-frames | {','.join(str(f) for f in accepted_frames) or '（无）'} |")
    lines.append("")
    if diff == 0 and missing == 0:
        if accepted:
            frames = ", ".join(f"f{r['frame']}" for r in accepted)
            lines.append(
                f"## 判定：PASS（{len(results) - len(accepted)} 帧一致 + {len(accepted)} 帧已登记例外 {frames}；"
                "例外差异见下表，不隐藏）"
            )
        else:
            lines.append(f"## 判定：PASS（{len(results)} 帧索引面逐像素一致）")
    else:
        lines.append(f"## 判定：FAIL（未登记差异 {diff} 帧，缺失 {missing} 帧）")
    if accepted or diff or missing:
        lines.append("")
        lines.append("| 帧 | 状态 | 差异像素 | 首个差异 (x,y) | fceux p | modern p |")
        lines.append("|---|---|---|---|---|---|")
        shown = 0
        for r in results:
            if r["status"] == "ok":
                continue
            if r["status"] == "missing":
                lines.append(f"| {r['frame']} | missing | — | — | — | — |")
            else:
                ft = r["first"]
                lines.append(
                    f"| {r['frame']} | {r['status']} | {r['mismatch']} | ({ft['x']},{ft['y']}) | "
                    f"{ft['fceux']:02x} | {ft['modern']:02x} |"
                )
            shown += 1
            if shown >= 40:
                lines.append(f"| … | 其余 {accepted.__len__() + diff + missing - 40} 帧略 | | | | |")
                break
    return "\n".join(lines) + "\n"


def parse_frames(spec: str) -> list[int]:
    """解析 `19,20,34-50` 形式帧清单。"""
    out: list[int] = []
    for part in spec.split(","):
        part = part.strip()
        if not part:
            continue
        if "-" in part:
            a, b = part.split("-", 1)
            out.extend(range(int(a), int(b) + 1))
        else:
            out.append(int(part))
    return out


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="P3 标题/开场逐帧索引面对拍")
    ap.add_argument("--case", required=True, help="场景名（title-none/title-start/intro-tas）")
    ap.add_argument("--fceux", required=True, help="FCEUX 基线目录（title_probe 输出）")
    ap.add_argument("--modern", required=True, help="modern 索引面目录")
    ap.add_argument("--from", dest="from_frame", type=int, default=None, help="起始帧（含）")
    ap.add_argument("--to", dest="to_frame", type=int, default=None, help="结束帧（含）")
    ap.add_argument("--frames", default=None, help="显式帧清单，如 19,20,34-50（覆盖 from/to）")
    ap.add_argument("--accept-frames", default=None,
                    help="已登记例外帧清单（如 361 或 19,29）：这些帧的差异标为 accepted，其余帧须 0 差异")
    ap.add_argument("--report", default=None, help="写入 Markdown 报告路径")
    ap.add_argument("--json", dest="json_out", default=None, help="写入 JSON 结果路径")
    ap.add_argument("--quiet", action="store_true")
    args = ap.parse_args(argv)

    try:
        fceux = load_side(Path(args.fceux), args.case)
        modern = load_side(Path(args.modern), args.case)
    except (FileNotFoundError, ValueError) as exc:
        print(f"[title_intro_diff] {exc}", file=sys.stderr)
        return 2

    if args.frames:
        frames = parse_frames(args.frames)
    else:
        lo = args.from_frame if args.from_frame is not None else max(fceux[1], modern[1])
        hi = args.to_frame if args.to_frame is not None else min(fceux[2], modern[2])
        if lo > hi:
            print(f"[title_intro_diff] 无效帧窗 {lo}..{hi}（fceux {fceux[1]}..{fceux[2]}, modern {modern[1]}..{modern[2]}）", file=sys.stderr)
            return 2
        frames = list(range(lo, hi + 1))

    accept_frames = parse_frames(args.accept_frames) if args.accept_frames else []
    results = compare(fceux, modern, frames, set(accept_frames))
    if accept_frames:
        matched = {r["frame"] for r in results if r["status"] == "accepted"}
        frame_set = set(frames)
        for f in accept_frames:
            if f not in matched:
                why = "不在本次帧窗内" if f not in frame_set else "无差异，无需例外"
                print(f"[title_intro_diff] WARN --accept-frames {f} 未匹配任何差异帧（{why}）",
                      file=sys.stderr)
    report = render_report(args.case, results, fceux[3], modern[3], accept_frames)
    if args.report:
        Path(args.report).write_text(report, encoding="utf-8")
    if args.json_out:
        Path(args.json_out).write_text(
            json.dumps({"case": args.case, "frames": frames, "accept_frames": accept_frames,
                        "results": results},
                       ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
        )
    accepted = [r for r in results if r["status"] == "accepted"]
    bad = [r for r in results if r["status"] not in ("ok", "accepted")]
    if not args.quiet:
        if bad:
            print(f"[title_intro_diff] FAIL {args.case}: {len(bad)}/{len(results)} 帧未登记不一致")
            for r in bad[:10]:
                if r["status"] == "diff":
                    ft = r["first"]
                    print(f"  f{r['frame']}: mismatch={r['mismatch']} first=({ft['x']},{ft['y']}) "
                          f"fceux={ft['fceux']:02x} modern={ft['modern']:02x}")
                else:
                    print(f"  f{r['frame']}: {r['status']} {r.get('detail','')}")
        else:
            if accepted:
                detail = "; ".join(
                    f"f{r['frame']}({r['mismatch']}px)" for r in accepted
                )
                print(f"[title_intro_diff] PASS {args.case}: {len(results) - len(accepted)} 帧一致 + "
                      f"{len(accepted)} 帧已登记例外（{detail}）")
            else:
                print(f"[title_intro_diff] PASS {args.case}: {len(results)} 帧索引面逐像素一致")
    if args.report and not args.quiet:
        print(f"[title_intro_diff] report → {args.report}")
    return 0 if not bad else 1


if __name__ == "__main__":
    raise SystemExit(main())
