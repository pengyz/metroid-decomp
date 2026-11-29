#!/usr/bin/env python3
"""TAS 差异族自动标注器。

把 #209 的手工分族（docs/findings/tas-diverge-clusters.md）工具化：输入一份 TAS 全片
（或小窗）产物——`report.json` + emu 帧 trace + rust state——逐帧输出
「族ID / 首差地址 / 差异字节数 / episode / 机制块(M1..M4)」，并给出族统计与
「前 10 族覆盖率」。

口径（与 #209 §2 完全一致，不新增启发式）：
- 差异帧：同帧 `$0400-$04FF` 任一字节不等；只比较两侧都有的帧。
- 首差地址：该帧最小差异偏移（0x400..0x4FF）；差异字节数：该帧不等字节总数。
- episode：连续差异帧的最大段（段间至少一个相等帧）。
- 族：episode 首帧的签名 (首差地址, 字节数)；族按帧数降序编号（帧数相同按地址、字节序）。
- 机制块：按 #209 §4 的观察规则机械归类（B 级）：
  * 首差 `$0401`            → M1（早期槽0 X 漂移族，含后段同签名复发）
  * 首差 `$0400` 且 26 B    → M3（密码后重建）
  * 首差 `$0400` 且 29 B    → M2（死亡/标题页翻转）
  * 其余                    → M4（中后期房间/滚屏族）

用法（输入全部显式给出，不写死 /tmp）：
  python3 tools/tas_cluster_label.py \
    --report /tmp/r199full/report.json \
    --emu    /tmp/r199full/emu-traces/tas-lordtom-metroid-100p-120540.frames.jsonl \
    --rust   /tmp/r199full/rust.state.jsonl \
    [--json /tmp/labels.jsonl] [--limit N] [--quiet-samples]

小窗产物同样可跑：把三份路径换成对应 run 的即可。
"""
import argparse, collections, hashlib, json, sys

M2_NBYTES, M3_NBYTES = 29, 26
# 与 emu 无关的固定比较面：$0400..$04FF 位于 ens(256B, 0x400) 与 rust iram 的 0x300..0x4FF。
IRAM_BASE, WIN_LEN = 0x0300, 0x0400  # iram[0x300:0x500] 内含 $0400-$04FF


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def want_frames(report):
    out = set()
    for f in report.get("compare", {}).get("frames", []):
        if not f.get("equal"):
            out.add(f["frame"])
    return out


def rust_page(line, want):
    o = json.loads(line)
    f = o.get("f")
    if f is None or f not in want:
        return None
    w = o.get("w") or {}
    iram = w.get("iram")
    if not iram:
        return None
    raw = bytes.fromhex(iram)
    if len(raw) < IRAM_BASE + WIN_LEN:
        return None
    return f, raw[IRAM_BASE:IRAM_BASE + WIN_LEN]


def emu_page(line, want):
    o = json.loads(line)
    f = o.get("f")
    if f is None or f not in want:
        return None
    w = o.get("w") or {}
    ens = w.get("ens")
    if not ens:
        return None
    return f, bytes.fromhex(ens)


def diff_page(emu, rust):
    dif = [i for i in range(256) if emu[i] != rust[i]]
    if not dif:
        return None
    return 0x400 + dif[0], len(dif)


def episodes(frames):
    eps, start, prev = [], frames[0], frames[0]
    for f in frames[1:]:
        if f != prev + 1:
            eps.append((start, prev))
            start = f
        prev = f
    eps.append((start, prev))
    return eps


def block_of(addr, nbytes):
    # #209 的 M1 只含首差 $0401 且字节数 18/20/21/22 的四族；其余 $0401（长尾）计入 M4，
    # 与 #209 §3.1 的块总数（M1=41,325 / M4=37,718）对齐。
    if addr == 0x401 and nbytes in (18, 20, 21, 22):
        return "M1"
    if addr == 0x400 and nbytes == M3_NBYTES:
        return "M3"
    if addr == 0x400 and nbytes == M2_NBYTES:
        return "M2"
    return "M4"


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--report", required=True)
    ap.add_argument("--emu", required=True)
    ap.add_argument("--rust", required=True)
    ap.add_argument("--json", default="", help="逐帧标注输出（JSONL）")
    ap.add_argument("--limit", type=int, default=0, help="只处理前 N 个差异帧（0=全部）")
    ap.add_argument("--quiet-samples", action="store_true")
    args = ap.parse_args()

    print("inputs:")
    for name, p in (("report", args.report), ("emu", args.emu), ("rust", args.rust)):
        print("  %-6s %s  sha256=%s" % (name, p, sha256(p)))
    report = json.load(open(args.report))
    want = want_frames(report)
    if args.limit:
        want = set(sorted(want)[: args.limit])
    rust = {}
    for line in open(args.rust):
        r = rust_page(line, want)
        if r:
            rust[r[0]] = r[1]
    rows = {}
    for line in open(args.emu):
        e = emu_page(line, want)
        if not e:
            continue
        f = e[0]
        if f not in rust:
            continue
        d = diff_page(e[1], rust[f])
        if d:
            rows[f] = d
    if not rows:
        sys.exit("没有可比较的差异帧（检查 report/emu/rust 是否同一 run）")

    frames = sorted(rows)
    eps = episodes(frames)
    fam = collections.Counter()
    fam_eps = collections.Counter()
    for a, b in eps:
        k = rows[a]
        fam[k] += b - a + 1
        fam_eps[k] += 1
    order = sorted(fam, key=lambda k: (-fam[k], k[0], k[1]))
    fam_id = {k: "F%d" % (i + 1) for i, k in enumerate(order)}

    labels = []
    for i, (a, b) in enumerate(eps):
        k = rows[a]  # 族 = episode 首帧签名（#209 口径）
        fam_block = block_of(k[0], k[1])  # 块按族判定，与族统计同口径（逐帧 addr/bytes 仍给当帧值）
        for f in range(a, b + 1):
            addr, nb = rows[f]
            labels.append({"frame": f, "family": fam_id[k], "addr": addr,
                           "nbytes": nb, "episode": i,
                           "block": fam_block})
    if args.json:
        with open(args.json, "w") as fh:
            for row in labels:
                fh.write(json.dumps(row) + "\n")
        print("wrote %s (%d rows)" % (args.json, len(labels)))

    total = len(frames)
    print("\ndiverge_frames=%d episodes=%d families=%d" % (total, len(eps), len(fam)))
    print("top families (frames, addr, bytes, episodes, block):")
    top10 = 0
    for k in order[:10]:
        c = fam[k]
        top10 += c
        print("  %-4s %7d  %-6s %2d  eps=%-2d %s" %
              (fam_id[k], c, hex(k[0]), k[1], fam_eps[k], block_of(k[0], k[1])))
    print("top10 frames=%d (%.2f%%)" % (top10, 100.0 * top10 / total))
    blocks = collections.Counter()
    for k, c in fam.items():
        blocks[block_of(k[0], k[1])] += c
    print("blocks: " + "  ".join("%s=%d(%.2f%%)" % (b, blocks[b], 100.0 * blocks[b] / total)
                                 for b in ("M1", "M2", "M3", "M4")))
    if not args.quiet_samples:
        print("samples: " + "  ".join("%s@%d" % (r["family"], r["frame"]) for r in labels[:6]))


if __name__ == "__main__":
    main()
