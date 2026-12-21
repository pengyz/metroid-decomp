#!/usr/bin/env python3
"""音频可听断言门禁：把「声音有没有真的出来」变成机械 PASS/FAIL（#258）。

输入：`game-contract`（modern）或 `game-oracle` 的 `game-shell-pc`（legacy）`--audio-dump` 产出的 44.1k/16bit/mono WAV（帧率 60 ⇒ 735 样本/帧）。
断言写法（可重复）：
    --assert "label@lo-hi:rms>=X:nonzero>=Y"
含义：区间 [lo*735, hi*735) 内 RMS >= X 且非零采样比例 >= Y 才算通过。

退出码（固定，文档与后续卡按此引用）：
    0  全部断言通过
    1  至少一条断言失败
    2  输入/规格错误（文件不存在、WAV 不是 44.1k mono 16bit、区间越界、断言格式错）

示例（#258 文档里的三条）：
    python3 tools/audio_assert.py --wav region.wav --assert "bgm@470-600:rms>=1000:nonzero>=0.9"
"""
from __future__ import annotations

import argparse
import json
import re
import struct
import sys
import wave

SAMPLE_RATE = 44100
FPS = 60
SAMPLES_PER_FRAME = SAMPLE_RATE // FPS  # 735

SPEC_RE = re.compile(
    r"^(?P<label>[^@]+)@(?P<lo>\d+)-(?P<hi>\d+):rms>=(?P<rms>\d+(?:\.\d+)?):nonzero>=(?P<nz>0(?:\.\d+)?|1(?:\.0+)?)$"
)


class SpecError(ValueError):
    pass


def parse_spec(text: str) -> tuple[str, int, int, float, float]:
    m = SPEC_RE.match(text.strip())
    if not m:
        raise SpecError(
            f"断言格式错：{text!r}（应为 label@lo-hi:rms>=X:nonzero>=Y，X/Y 为非负数，Y 在 0..1）"
        )
    lo, hi = int(m["lo"]), int(m["hi"])
    if hi <= lo:
        raise SpecError(f"区间非法：{text!r}（hi 必须大于 lo）")
    return m["label"].strip(), lo, hi, float(m["rms"]), float(m["nz"])


def load_mono16(wav_path: str) -> tuple[list[int], int]:
    try:
        with wave.open(wav_path, "rb") as w:
            if w.getnchannels() != 1 or w.getsampwidth() != 2 or w.getframerate() != SAMPLE_RATE:
                raise SpecError(
                    f"WAV 必须是 {SAMPLE_RATE}Hz/16bit/mono（实际 {w.getframerate()}Hz/"
                    f"{w.getsampwidth() * 8}bit/{w.getnchannels()}ch）"
                )
            n = w.getnframes()
            raw = w.readframes(n)
    except OSError as exc:
        raise SpecError(f"读不到 WAV：{wav_path}（{exc}）") from exc
    return list(struct.unpack("<%dh" % n, raw)), n


def measure(samples: list[int], lo: int, hi: int) -> tuple[float, int, float, int]:
    start, end = lo * SAMPLES_PER_FRAME, hi * SAMPLES_PER_FRAME
    if end > len(samples):
        # --audio-dump 的尾帧可能比 frames*735 少几个采样（实测 600 帧少 9 个）；
        # 缺口不超过一帧时按实际可用采样截断（并在结果里如实打印 n），超过则报错。
        if end - len(samples) <= SAMPLES_PER_FRAME and start < len(samples):
            end = len(samples)
        else:
            raise SpecError(
                f"区间 {lo}-{hi} 超出 WAV 长度：需要 {end} 个采样，实际 {len(samples)}"
                f"（≈{len(samples) // SAMPLES_PER_FRAME} 帧）"
            )
    seg = samples[start:end]
    n = len(seg)
    if n == 0:
        raise SpecError(f"区间 {lo}-{hi} 为空")
    rms = (sum(x * x for x in seg) / n) ** 0.5
    peak = max(abs(x) for x in seg)
    nonzero = sum(1 for x in seg if x != 0) / n
    return rms, peak, nonzero, n


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="音频可听断言门禁（PASS/FAIL + 固定退出码）")
    ap.add_argument("--wav", required=True, help="--audio-dump 产物（44.1k/16bit/mono）")
    ap.add_argument("--json-out", help="把每条断言的结构化结果写成 JSON")
    ap.add_argument(
        "--assert",
        dest="assertions",
        action="append",
        required=True,
        metavar="SPEC",
        help='断言：label@lo-hi:rms>=X:nonzero>=Y（可重复）',
    )
    args = ap.parse_args(argv)

    try:
        specs = [parse_spec(a) for a in args.assertions]
        samples, total = load_mono16(args.wav)
    except SpecError as exc:
        print(f"[audio-assert] 输入错误：{exc}", file=sys.stderr)
        return 2

    failed = 0
    results: list[dict] = []
    print(f"[audio-assert] wav={args.wav} 采样={total}（≈{total // SAMPLES_PER_FRAME} 帧）")
    for label, lo, hi, min_rms, min_nz in specs:
        try:
            rms, peak, nonzero, n = measure(samples, lo, hi)
        except SpecError as exc:
            print(f"[audio-assert] 输入错误：{exc}", file=sys.stderr)
            return 2
        ok = rms >= min_rms and nonzero >= min_nz
        if not ok:
            failed += 1
        why = ""
        if rms < min_rms:
            why += f" rms {rms:.1f} < {min_rms}"
        if nonzero < min_nz:
            why += f" nonzero {nonzero:.3f} < {min_nz}"
        print(
            f"[{'PASS' if ok else 'FAIL'}] {label} f{lo}-{hi} "
            f"rms={rms:.1f} peak={peak} nonzero={nonzero:.3f} n={n}{why}"
        )
        results.append(
            {
                "id": label,
                "window": f"{lo}-{hi}",
                "rms": round(rms, 3),
                "peak": peak,
                "nonzero": round(nonzero, 4),
                "pass": ok,
                "failure": why.strip(),
            }
        )

    if args.json_out:
        payload = {
            "schema": 1,
            "tool": "audio_assert",
            "wav": args.wav,
            "samples": total,
            "asserts": results,
            "pass": failed == 0,
        }
        with open(args.json_out, "w", encoding="utf-8") as f:
            json.dump(payload, f, ensure_ascii=False, indent=2)
            f.write("\n")

    print(f"[audio-assert] {'PASS' if failed == 0 else 'FAIL'}（{len(specs) - failed}/{len(specs)} 条通过）")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
