#!/usr/bin/env python3
"""#446 run manifest：make/check（防假绿）。

`run_id` = 内容哈希：把 manifest 除 `run_id` 外的全部内容按 canonical JSON
（sort_keys、无空格）做 sha256。因此手改 `pairing`/`frames`/哈希而不同时改
`run_id`，check 必 rc=2。

`check` 默认必须同时给 `--fm2 --inputlog` 与 `--emu`（别名 `--raw`）/`--rust`
（别名 `--dump`），否则 rc=2。`--allow-unverified` 只做内部自洽（run_id 重算、
字段类型、帧数非负），并打印「不得写进基线」；它不验输入文件的 sha256。

退出码：0 ok；2 缺输入/格式错/哈希或 run_id 不符。
"""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
import time
from pathlib import Path

SCHEMA = 1
REQUIRED_INPUTS = ("fm2_sha256", "inputlog_sha256", "emu_trace_sha256", "rust_state_sha256")


class ManifestError(Exception):
    pass


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def count_jsonl(path: Path) -> int:
    n = 0
    with path.open("r", encoding="utf-8") as fh:
        for line in fh:
            if line.strip():
                n += 1
    return n


def canonical(payload: dict) -> bytes:
    body = {k: v for k, v in payload.items() if k != "run_id"}
    return json.dumps(body, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode()


def compute_run_id(payload: dict) -> str:
    return hashlib.sha256(canonical(payload)).hexdigest()


def build(fm2: Path, inputlog: Path, emu: Path, rust: Path, emu_name: str,
          emu_version: str, pairing: dict) -> dict:
    for p, label in ((fm2, "--fm2"), (inputlog, "--inputlog"), (emu, "--emu"), (rust, "--rust")):
        if not p.is_file():
            raise ManifestError(f"{label} 不存在: {p}")
    payload = {
        "schema": SCHEMA,
        "created_at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "inputs": {
            "fm2_sha256": sha256_file(fm2),
            "inputlog_sha256": sha256_file(inputlog),
            "emu_trace_sha256": sha256_file(emu),
            "rust_state_sha256": sha256_file(rust),
        },
        "domain": {
            "emu_frames": count_jsonl(emu),
            "rust_frames": count_jsonl(rust),
        },
        "emulator": {"name": emu_name, "version": emu_version},
        "pairing": pairing,
    }
    payload["run_id"] = compute_run_id(payload)
    return payload


def _load(path: Path) -> dict:
    if not path.is_file():
        raise ManifestError(f"manifest 不存在: {path}")
    try:
        obj = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        raise ManifestError(f"manifest 不是合法 JSON: {exc}") from exc
    if not isinstance(obj, dict):
        raise ManifestError("manifest 顶层必须是对象")
    return obj


def _self_check(obj: dict) -> list[str]:
    errs: list[str] = []
    if obj.get("schema") != SCHEMA:
        errs.append(f"schema != {SCHEMA}")
    inputs = obj.get("inputs") or {}
    for key in REQUIRED_INPUTS:
        v = inputs.get(key)
        if not isinstance(v, str) or len(v) != 64:
            errs.append(f"inputs.{key} 不是 64 位 hex")
    domain = obj.get("domain") or {}
    for key in ("emu_frames", "rust_frames"):
        v = domain.get(key)
        if not isinstance(v, int) or v < 0:
            errs.append(f"domain.{key} 不是非负整数")
    if not isinstance(obj.get("pairing"), dict):
        errs.append("pairing 不是对象")
    run_id = obj.get("run_id")
    if not isinstance(run_id, str) or run_id != compute_run_id(obj):
        errs.append("run_id 与内容哈希不符（manifest 被改过，或 run_id 未重算）")
    return errs


def cmd_make(args) -> int:
    pairing = {}
    if args.pairing_json:
        try:
            pairing = json.loads(Path(args.pairing_json).read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as exc:
            print(f"manifest make: --pairing-json 读取失败: {exc}", file=sys.stderr)
            return 2
        if not isinstance(pairing, dict):
            print("manifest make: --pairing-json 顶层必须是对象", file=sys.stderr)
            return 2
    try:
        payload = build(args.fm2, args.inputlog, args.emu, args.rust,
                        args.emu_name, args.emu_version, pairing)
    except ManifestError as exc:
        print(f"manifest make: {exc}", file=sys.stderr)
        return 2
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"ok": True, "run_id": payload["run_id"], "out": str(args.out)}))
    return 0


def cmd_check(args) -> int:
    try:
        obj = _load(args.manifest)
    except ManifestError as exc:
        print(f"manifest check: {exc}", file=sys.stderr)
        return 2
    errs = _self_check(obj)
    if errs:
        print("manifest check: FAIL —— " + "；".join(errs), file=sys.stderr)
        return 2
    raw = args.raw or args.emu
    dump = args.dump or args.rust
    if args.allow_unverified:
        print("manifest check: WARN --allow-unverified：只做自洽，读数不得写进基线", file=sys.stderr)
        print(json.dumps({"ok": True, "verified": False, "run_id": obj["run_id"],
                          "note": "不得写进基线"}))
        return 0
    if not (args.fm2 and args.inputlog and raw and dump):
        print("manifest check: 缺 --fm2/--inputlog/--emu(--raw)/--rust(--dump)；"
              "需要自洽请显式 --allow-unverified", file=sys.stderr)
        return 2
    inputs = obj["inputs"]
    pairs = [
        ("fm2_sha256", args.fm2),
        ("inputlog_sha256", args.inputlog),
        ("emu_trace_sha256", raw),
        ("rust_state_sha256", dump),
    ]
    for key, path in pairs:
        path = Path(path)
        if not path.is_file():
            print(f"manifest check: 输入不存在: {path}", file=sys.stderr)
            return 2
        got = sha256_file(path)
        if got != inputs[key]:
            print(f"manifest check: FAIL —— {key} 不符：manifest {inputs[key]}，实际 {got}",
                  file=sys.stderr)
            return 2
    if count_jsonl(Path(raw)) != obj["domain"]["emu_frames"]:
        print("manifest check: FAIL —— emu 帧数与 manifest 不符", file=sys.stderr)
        return 2
    if count_jsonl(Path(dump)) != obj["domain"]["rust_frames"]:
        print("manifest check: FAIL —— rust 帧数与 manifest 不符", file=sys.stderr)
        return 2
    print(json.dumps({"ok": True, "verified": True, "run_id": obj["run_id"]}))
    return 0


def build_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description="run manifest make/check（#446）")
    sub = ap.add_subparsers(dest="cmd", required=True)

    mk = sub.add_parser("make")
    mk.add_argument("--fm2", required=True, type=Path)
    mk.add_argument("--inputlog", required=True, type=Path)
    mk.add_argument("--emu", required=True, type=Path)
    mk.add_argument("--rust", required=True, type=Path)
    mk.add_argument("--emu-name", default="FCEUX")
    mk.add_argument("--emu-version", default="2.2.3")
    mk.add_argument("--pairing-json", default=None)
    mk.add_argument("--out", required=True, type=Path)
    mk.set_defaults(func=cmd_make)

    ck = sub.add_parser("check")
    ck.add_argument("--manifest", required=True, type=Path)
    ck.add_argument("--fm2", type=Path, default=None)
    ck.add_argument("--inputlog", type=Path, default=None)
    ck.add_argument("--emu", type=Path, default=None)
    ck.add_argument("--rust", type=Path, default=None)
    ck.add_argument("--raw", type=Path, default=None, help="--emu 的别名（#444 清单用名）")
    ck.add_argument("--dump", type=Path, default=None, help="--rust 的别名（#444 清单用名）")
    ck.add_argument("--allow-unverified", action="store_true")
    ck.set_defaults(func=cmd_check)
    return ap


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
