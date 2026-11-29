#!/usr/bin/env python3
"""从 emu 全页 trace 检测停拍帧（#215 的真值定义）。

定义（卡面）：停拍帧 f 满足同一 emu 全页 trace 中 `page[f] == page[f+1]`，
其中 page 只含被 watch 的 `$0400-$04FF`（emu frames.jsonl 的 `w.ens`）。

本脚本只做检测与计数，不生成表：先量出这套定义的候选规模，再决定是否可当
lag 表的真值来源。

用法：
  python3 tools/detect_emu_stalls.py --frames-jsonl DIR_OR_FILE [--strict] [--json OUT]

  --strict  只保留「单帧平段」：page[f]!=page[f-1] 且 page[f]==page[f+1]
            （排除 boot/朗读等长时间不变段与噪声平段）。
"""
import argparse, glob, json, os, sys


def load_pages(path):
    files = []
    if os.path.isdir(path):
        files = sorted(glob.glob(os.path.join(path, "*.frames.jsonl")))
    else:
        files = [path]
    pages = {}
    for p in files:
        with open(p) as fh:
            for line in fh:
                line = line.strip()
                if not line:
                    continue
                o = json.loads(line)
                f = o.get("f")
                w = (o.get("w") or {}).get("ens")
                if not f or not w:
                    continue
                pages[f] = bytes.fromhex(w)
    return pages, files


def detect(pages, strict=False):
    fs = sorted(pages)
    if strict:
        return [f for f in fs[1:-1] if pages[f] != pages[f - 1] and pages[f] == pages[f + 1]]
    return [f for f in fs[:-1] if pages[f] == pages[f + 1]]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--frames-jsonl", required=True)
    ap.add_argument("--strict", action="store_true")
    ap.add_argument("--json", default="")
    args = ap.parse_args()
    pages, files = load_pages(args.frames_jsonl)
    if not pages:
        sys.exit("没读到任何含 w.ens 的帧记录")
    fs = sorted(pages)
    stops = detect(pages, strict=args.strict)
    out = {
        "source_files": [os.path.basename(x) for x in files],
        "frames_covered": [fs[0], fs[-1]],
        "frame_count": len(fs),
        "mode": "strict_flat" if args.strict else "equal_pair",
        "stop_count": len(stops),
        "stops": stops,
    }
    if args.json:
        with open(args.json, "w") as fh:
            json.dump(out, fh, indent=1)
        print("wrote %s" % args.json)
    print("frames %d..%d (%d)  mode=%s  stops=%d" % (fs[0], fs[-1], len(fs), out["mode"], len(stops)))
    print("first 40:", stops[:40])


if __name__ == "__main__":
    main()
