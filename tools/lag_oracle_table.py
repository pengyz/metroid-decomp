#!/usr/bin/env python3
"""lag 帧表 oracle 生成器（#201）。

把 emu（Mesen）侧 cputrace 的**主循环体执行计数**整理成逐帧 lag 表，
再生成 Rust 侧可编译的常量模块与 JSON 侧车（同源、可复现、逐字节稳定）。

用法（两步分离，trace 采集与表生成各管一段）：

    # ① 采 trace（场景 DSL：cputrace C0D3 + cputrace C0C9）
    python3 tools/scenario_run.py run <scenario.txt>
    # ② 由 trace 生成表（只读 trace，不改 trace）
    python3 tools/lag_oracle_table.py --from-cputrace <name>.cputrace.log \
        --frames 5215 --movie movies/lordtom-metroid-100p.inputlog \
        --out-json tools/lag_oracle/lag-frames.json \
        --out-rs crates/game-core/src/frame/lag_oracle_table.rs

判据（本工具唯一实现，Rust 侧不重复判定；#203 `docs/spec/lag-dset-audit.md`）：

  按 cputrace 行的 `hf=`（harness 局部帧号）分组；
  `hf` 组内 `pc == $C0D3` 次数 == 0 且 `pc == $C0C9` 次数 > 0 ⇒ lag；
  输出 tick = hf + 1（与 Rust / TAS rust 腿帧号同锚）。

不使用 `f=`（Mesen frameCount，错位）；不做 boot 截断、不做经验偏移。
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
C0D3 = "C0D3"
C0C9 = "C0C9"
HF_RE = re.compile(r"\bhf=(\d+)\b")
PC_RE = re.compile(r"\bpc=([0-9A-F]{4})\b")

# boot 段边界（tick < 21）：Mesen 侧 GameMode 第一次为 0 是 f21。
# A 级证据：analysis/traces/case-lag-parity.frames.jsonl 的 f20 GM=1/MR=0、
# f21 GM=0、f27/f28 MR=2、f29 MR=8。边界取 21 或 28 对分类等价——三个 boot
# lag（3/7/14）都 <21；固定按 tick，不按 lag 帧猜。
BOOT_END_TICK = 21


def parse_cputrace(path: Path) -> dict[int, tuple[int, int]]:
    """返回 {hf: (C0D3 次数, C0C9 次数)}。

    只看 `pc=C0D3` / `pc=C0C9` 的执行回调行（#195 D 集判据两条件）。
    """
    hits: dict[int, list[int]] = {}
    with path.open("r", encoding="utf-8", errors="replace") as f:
        for line in f:
            if "pc=" not in line:
                continue
            mpc = PC_RE.search(line)
            if not mpc or mpc.group(1) not in (C0D3, C0C9):
                continue
            mh = HF_RE.search(line)
            if not mh:
                continue
            hf = int(mh.group(1))
            slot = hits.setdefault(hf, [0, 0])
            slot[0 if mpc.group(1) == C0D3 else 1] += 1
    return {hf: (v[0], v[1]) for hf, v in hits.items()}


def lag_ticks(hits: dict[int, tuple[int, int]]) -> list[int]:
    """lag tick = hf+1，其中 hf 组内 `C0D3==0 && C0C9>0`。"""
    return sorted(hf + 1 for hf, (c0d3, c0c9) in hits.items() if c0d3 == 0 and c0c9 > 0)


def load_emu_pages(path: Path) -> dict[int, bytes]:
    """读 Mesen `.frames.jsonl`，取 `w.ens`（$0400-$04FF 整页）按帧索引。"""
    pages: dict[int, bytes] = {}
    with path.open(encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if not line:
                continue
            row = json.loads(line)
            w = row.get("w") or {}
            ens = w.get("ens")
            if ens:
                pages[int(row["f"])] = bytes.fromhex(ens)
    return pages


def slot_mask(prev: bytes, cur: bytes) -> int:
    """逐槽 bit6 parity：data05（槽内 offset 5）bit6 翻转 ⇒ 该槽本拍执行过 UpdateEnemy。"""
    mask = 0
    for i in range(6):
        off = 16 * i + 5
        if off >= len(prev) or off >= len(cur):
            break
        if ((prev[off] ^ cur[off]) & 0x40) != 0:
            mask |= 1 << i
    return mask


def plan_masks(e_start: int, d_frame: int, pages: dict[int, bytes]) -> list[int]:
    """e_start..=d_frame 逐拍 slots_mask（按 emu 页 bit6 翻转推导；缺页 fail-loud）。"""
    masks: list[int] = []
    for frame in range(e_start, d_frame + 1):
        cur = pages.get(frame)
        prev = pages.get(frame - 1)
        if cur is None or prev is None:
            raise SystemExit(f"plan_masks: 缺帧页 f{frame} 或 f{frame-1}")
        masks.append(slot_mask(prev, cur))
    return masks


def plan_entries(ticks: list[int], pages: dict[int, bytes]) -> list[tuple[int, int]]:
    """按 emu 页表把 lag 命中帧换算 e/d（#285 §0 迁移规则，apply 坐标）。

    - 命中帧 h 起两拍静止：`page[h]==page[h+1]!=page[h+2]` ⇒ e=[h,h+1], d=h+2；
    - 命中帧 h 恰是恢复拍：`page[h-2]==page[h-1]!=page[h]` ⇒ e=[h-2,h-1], d=h；
    - 其余帧页面上无「两拍静止」窗，保持 #201 整次跳过（不产出计划）。
    """
    plans: list[tuple[int, int]] = []
    for h in ticks:
        p = pages.get(h)
        if p is None:
            continue
        p1, p2 = pages.get(h + 1), pages.get(h + 2)
        pm2, pm1 = pages.get(h - 2), pages.get(h - 1)
        if p1 is not None and p2 is not None and p == p1 and p1 != p2:
            plans.append((h, h + 2))
        elif pm2 is not None and pm1 is not None and pm2 == pm1 and pm1 != p:
            plans.append((h - 2, h))
    plans.sort()
    return plans


def classify(ticks: list[int], boot_end: int = BOOT_END_TICK) -> tuple[list[int], list[int]]:
    """按 boot 边界拆分 lag tick，返回 (boot, gameplay)。

    `tick < boot_end` 为 boot 段（GameMode 尚未进游戏），其余为 gameplay。
    拆分只依赖已定的 boot 边界，不按帧号白名单。
    """
    boot = [t for t in ticks if t < boot_end]
    gameplay = [t for t in ticks if t >= boot_end]
    return boot, gameplay


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def render_rs(ticks: list[int], *, movie_sha: str, trace_sha: str, frames: int,
              command: str, kind: str = "all",
              plans: list[tuple[int, int]] | None = None,
              pages: dict[int, bytes] | None = None) -> str:
    body = ",\n    ".join(str(t) for t in ticks)
    plan_body = ",\n    ".join(
        "LagPlan { e_start: %d, d_frame: %d, masks: &[%s] }" % (
            e, d, ", ".join(str(m) for m in plan_masks(e, d, pages)))
        for e, d in (plans or []))
    tpl = """//! 本文件由 `tools/lag_oracle_table.py` 生成，**禁止手改**（#201/#205）。
//!
//! 来源（同源可复现）：
//! - movie: `movies/lordtom-metroid-100p.inputlog` sha256 `__MOVIE__`
//! - trace: Mesen cputrace（`cputrace C0D3` + `cputrace C0C9`）sha256 `__TRACE__`
//! - 生成命令: `__CMD__`
//! - 覆盖: 窗口 trace（tick 1..=__FRAMES__ 内共 __N__ 帧）；kind=`__KIND__`
//!
//! 判据（#203/#205 `docs/spec/lag-dset-audit.md`）：按 cputrace `hf` 分组，
//! `hf` 组内 `C0D3` 次数 == 0 且 `C0C9` 次数 > 0 ⇒ lag；tick = hf+1。
//! boot/gameplay 以 `tick < 21` 拆分（GameMode 首次为 0 在 f21）。
//! Rust 侧只做查表，不重算判定规则。

/// oracle lag 帧（升序）。`is_lag` 用二分查找。
pub(crate) const LAG_FRAMES: &[u32] = &[
    __BODY__
];

/// 表是否已启用（表非空）。空表时保持 #199 模型判定原行为。
pub(crate) const ACTIVE: bool = !LAG_FRAMES.is_empty();

/// 【#285/#286】e/d 相位计划：e 段逐拍静止、d 拍恢复（`e_start..d_frame` 为静止拍）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LagPlan {
    pub e_start: u32,
    pub d_frame: u32,
    /// #292：e_start..=d_frame 逐拍 slots_mask（bit i=槽 i 本拍跑 UpdateEnemy）。
    pub masks: &'static [u8],
}

/// 生成器从 emu 帧表（`--emu-frames` 的 `w.ens` 整页）推导；无计划帧保持 #201 整次跳过。
pub(crate) const LAG_PLANS: &[LagPlan] = &[
    __PLANS__
];

/// 覆盖本帧的计划（`e_start <= frame < d_frame`）；查不到返回 None。
pub(crate) fn plan_for(frame: u32) -> Option<&'static LagPlan> {
    match LAG_PLANS.binary_search_by_key(&frame, |p| p.e_start) {
        Ok(i) => Some(&LAG_PLANS[i]),
        Err(0) => None,
        Err(i) => LAG_PLANS
            .get(i - 1)
            .filter(|p| frame < p.d_frame),
    }
}

/// e/d 单步门（#285 状态机）：
/// - 命中计划：e 段拍与 d 拍分别跳过/放行，并维护 `e_left`；
/// - 计划外的 lag 命中帧：退回 #201 的整次跳过（不改变判定规则）。
pub(crate) fn gate_step(frame: u32, e_left: u8, lag_hit: bool,
                        plan: Option<&LagPlan>) -> (bool, u8) {
    if let Some(p) = plan {
        let len = p.d_frame - p.e_start;
        if frame == p.e_start {
            return (true, (len - 1) as u8);
        }
        if frame == p.d_frame {
            return (false, 0);
        }
        if frame > p.e_start && frame < p.d_frame {
            return (true, (p.d_frame - frame - 1) as u8);
        }
    }
    if e_left > 0 {
        return (true, e_left - 1);
    }
    (lag_hit, 0)
}

/// 编译进二进制的窗口表（供壳层/命令行核对传入 sidecar 是否与本构建一致）。
pub fn frames() -> &'static [u32] {
    LAG_FRAMES
}

/// 只解析 sidecar 文本里的 `lag_frames` 数组（不校验 sha；sha 期望值由调用方给）。
/// 供壳层/`rust_screenshot` 的命令行入口使用：纯函数、无 I/O。
pub fn sidecar_frames(text: &str) -> Result<Vec<u32>, TableError> {
    let arr = find_array(text, "lag_frames").ok_or(TableError::MissingFrames)?;
    let mut out: Vec<u32> = Vec::new();
    for tok in arr.split(',') {
        let tok = tok.trim();
        if tok.is_empty() {
            continue;
        }
        match tok.parse::<u32>() {
            Ok(v) => out.push(v),
            Err(_) => return Err(TableError::BadFrame(tok.to_string())),
        }
    }
    if out.windows(2).any(|w| w[0] >= w[1]) {
        return Err(TableError::NotSorted);
    }
    Ok(out)
}

/// 本帧是否 oracle 记录的 lag 帧。
pub(crate) fn is_lag(frame: u32) -> bool {
    is_lag_in(LAG_FRAMES, frame)
}

/// 查表（二分；`table` 必须升序）——测试可注入合成表。
pub(crate) fn is_lag_in(table: &[u32], frame: u32) -> bool {
    table.binary_search(&frame).is_ok()
}

/// sidecar 表文件不合格（sha 不符/结构缺失/帧非法）——调用方必须 fail-loud。
#[derive(Debug, PartialEq, Eq)]
pub enum TableError {
    MissingMovieSha,
    MissingTraceSha,
    MovieShaMismatch,
    TraceShaMismatch,
    MissingFrames,
    BadFrame(String),
    NotSorted,
}

/// 校验 sidecar JSON 文本对**本构建期望的 movie/trace sha** 与帧表；返回帧表。
///
/// 「表文件与构建对不上就必须报错而不是静默跳过」的唯一实现（#201 卡面③）：
/// 只扫固定两键+数组，不引入 serde 依赖。
pub(crate) fn verify_table_text(text: &str, expected_movie_sha: &str,
                                expected_trace_sha: &str) -> Result<Vec<u32>, TableError> {
    let movie = find_str(text, "movie_sha256").ok_or(TableError::MissingMovieSha)?;
    let trace = find_str(text, "trace_sha256").ok_or(TableError::MissingTraceSha)?;
    if movie != expected_movie_sha {
        return Err(TableError::MovieShaMismatch);
    }
    if trace != expected_trace_sha {
        return Err(TableError::TraceShaMismatch);
    }
    let arr = find_array(text, "lag_frames").ok_or(TableError::MissingFrames)?;
    let mut out: Vec<u32> = Vec::new();
    for tok in arr.split(',') {
        let tok = tok.trim();
        if tok.is_empty() {
            continue;
        }
        match tok.parse::<u32>() {
            Ok(v) => out.push(v),
            Err(_) => return Err(TableError::BadFrame(tok.to_string())),
        }
    }
    if out.windows(2).any(|w| w[0] >= w[1]) {
        return Err(TableError::NotSorted);
    }
    Ok(out)
}

fn find_str<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("{q}{key}{q}", q = '"');
    let start = text.find(&pat)?;
    let after = &text[start + pat.len()..];
    let colon = after.find(':')?;
    let rest = after[colon + 1..].trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn find_array<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("{q}{key}{q}", q = '"');
    let start = text.find(&pat)?;
    let after = &text[start + pat.len()..];
    let open = after.find('[')?;
    let close = after[open..].find(']')?;
    Some(&after[open + 1..open + close])
}
"""
    return (tpl.replace("__MOVIE__", movie_sha)
               .replace("__TRACE__", trace_sha)
               .replace("__CMD__", command)
               .replace("__FRAMES__", str(frames))
               .replace("__N__", str(len(ticks)))
               .replace("__KIND__", kind)
               .replace("__BODY__", body)
               .replace("__PLANS__", plan_body))


def main() -> int:
    ap = argparse.ArgumentParser(description="生成 lag 帧表（hf+1 口径，#203）")
    ap.add_argument("--from-cputrace", required=True, type=Path, help="Mesen cputrace 日志")
    ap.add_argument("--frames", type=int, default=0, help="窗口覆盖上限（仅校验用，不参与判定）")
    ap.add_argument("--movie", type=Path, default=ROOT / "movies" / "lordtom-metroid-100p.inputlog",
                    help="对应影片（用于记录 sha256）")
    ap.add_argument("--out-json", required=True, type=Path)
    ap.add_argument("--out-rs", required=True, type=Path)
    ap.add_argument("--only", choices=("all", "boot", "gameplay"), default="all",
                    help="写表时选用哪一类 lag（默认 all；gameplay=排除 boot 段）")
    ap.add_argument("--boot-end", type=int, default=BOOT_END_TICK,
                    help=f"boot 段上界（tick < N 为 boot；默认 {BOOT_END_TICK}，见模块注释）")
    ap.add_argument("--emit", choices=("d", "apply"), default="d",
                    help="写入 Rust 表的坐标：d=D 集坐标(tick)，apply=引擎应用坐标(D−1)")
    ap.add_argument("--expect-d", default="", help="逗号分隔的期望 gameplay lag tick（D 集校验）")
    ap.add_argument("--emu-frames", type=Path, default=None,
                    help="对应 Mesen `.frames.jsonl`（用于推导 e/d 计划；缺省则不产出计划）")
    args = ap.parse_args()

    if not args.from_cputrace.exists():
        print(f"trace 不存在: {args.from_cputrace}", file=sys.stderr)
        return 1
    if not args.movie.exists():
        print(f"movie 不存在: {args.movie}", file=sys.stderr)
        return 1

    trace = args.from_cputrace
    movie_sha = sha256_file(args.movie)
    trace_sha = sha256_file(trace)
    hits = parse_cputrace(trace)
    ticks = lag_ticks(hits)
    boot, gameplay = classify(ticks, args.boot_end)
    selected = {"all": ticks, "boot": boot, "gameplay": gameplay}[args.only]
    if args.frames:
        over = [t for t in ticks if t > args.frames]
        if over:
            print(f"警告: {len(over)} 帧超出 --frames 窗口（前3: {over[:3]}）", file=sys.stderr)

    apply_offset = -1 if args.emit == "apply" else 0
    emitted = [t + apply_offset for t in selected]
    pages = load_emu_pages(args.emu_frames) if args.emu_frames else {}
    plans = plan_entries(emitted, pages)
    if plans and pages is None:
        raise SystemExit("plan_entries 需要 pages")
    coverage = max(ticks) if ticks else 0
    command = " ".join([sys.executable, "tools/lag_oracle_table.py",
                        "--from-cputrace", str(trace), "--frames", str(args.frames),
                        "--movie", str(args.movie), "--out-json", str(args.out_json),
                        "--out-rs", str(args.out_rs), "--only", args.only])

    payload = {
        "rule": "hf group: count(C0D3)==0 && count(C0C9)>0; tick = hf+1; "
                f"boot if tick < {args.boot_end}",
        "kind": args.only,
        "boot_end_tick": args.boot_end,
        "movie": str(args.movie.relative_to(ROOT) if args.movie.is_absolute() and args.movie.is_relative_to(ROOT) else args.movie),
        "movie_sha256": movie_sha,
        "trace": str(trace),
        "trace_sha256": trace_sha,
        "frames": args.frames,
        "lag_frames_boot": boot,
        "lag_frames_gameplay": gameplay,
        "lag_frames": emitted,
        "lag_frames_d": selected,
        "lag_apply_frames": [t - 1 for t in selected],
        "lag_plans": [[e, d] for e, d in plans],
        "emit": args.emit,
        "apply_offset": apply_offset,
        "command": command,
    }
    canonical = {k: v for k, v in payload.items() if k != "command"}
    payload["data_sha256"] = hashlib.sha256(
        json.dumps(canonical, ensure_ascii=False, sort_keys=True,
                   separators=(",", ":")).encode("utf-8")).hexdigest()
    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    args.out_json.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n",
                             encoding="utf-8")
    args.out_rs.parent.mkdir(parents=True, exist_ok=True)
    args.out_rs.write_text(render_rs(emitted, movie_sha=movie_sha, trace_sha=trace_sha, pages=pages,
                                     frames=args.frames, command=command,
                                     kind=f"{args.only}/emit={args.emit}",
                                     plans=plans),
                           encoding="utf-8")

    hf_total = len(hits)
    print(f"hf 组: {hf_total}；lag tick: {len(ticks)}（覆盖 1..{coverage}）；"
          f"boot={len(boot)} gameplay={len(gameplay)}；写表 kind={args.only} 共 {len(selected)}")
    print(f"  json: {args.out_json}")
    print(f"  rust: {args.out_rs}")
    if args.expect_d:
        expect = [int(x) for x in args.expect_d.split(",") if x.strip()]
        missing = sorted(set(expect) - set(gameplay))
        extra = sorted(set(gameplay) - set(expect))
        print(f"D 集校验(gameplay): 缺 {len(missing)}，多 {len(extra)}")
        if missing:
            print(f"  缺: {missing[:20]}")
        if extra:
            print(f"  多: {extra[:20]}")
        if missing or extra:
            return 4
    return 0


if __name__ == "__main__":
    sys.exit(main())
