#!/usr/bin/env python3
"""#446 run manifest 单测。"""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

TOOL = Path(__file__).resolve().parents[1] / "tas_run_manifest.py"


def make_inputs(tmp: Path) -> dict:
    fm2 = tmp / "m.fm2"; fm2.write_bytes(b"FM2\x00test")
    il = tmp / "m.inputlog"; il.write_text("[]\n")
    emu = tmp / "emu.jsonl"
    emu.write_text("\n".join(json.dumps({"f": i}) for i in range(3)) + "\n")
    rust = tmp / "rust.jsonl"
    rust.write_text("\n".join(json.dumps({"f": i}) for i in range(3)) + "\n")
    return {"fm2": fm2, "inputlog": il, "emu": emu, "rust": rust}


def run(*args, **kw):
    return subprocess.run([sys.executable, str(TOOL), *[str(a) for a in args]],
                          capture_output=True, text=True, **kw)


def make_manifest(tmp: Path, inp: dict, pairing: dict | None = None) -> Path:
    out = tmp / "manifest.json"
    args = ["make", "--fm2", inp["fm2"], "--inputlog", inp["inputlog"],
            "--emu", inp["emu"], "--rust", inp["rust"], "--out", out]
    if pairing is not None:
        pj = tmp / "pairing.json"
        pj.write_text(json.dumps(pairing))
        args += ["--pairing-json", pj]
    p = run(*args)
    assert p.returncode == 0, p.stderr
    return out


def test_make_and_check_ok(tmp_path):
    inp = make_inputs(tmp_path)
    m = make_manifest(tmp_path, inp, {"shift": 0})
    p = run("check", "--manifest", m, "--fm2", inp["fm2"], "--inputlog", inp["inputlog"],
            "--emu", inp["emu"], "--rust", inp["rust"])
    assert p.returncode == 0, p.stderr
    assert json.loads(p.stdout)["verified"] is True


def test_check_missing_inputs_rc2(tmp_path):
    inp = make_inputs(tmp_path)
    m = make_manifest(tmp_path, inp)
    p = run("check", "--manifest", m, "--fm2", inp["fm2"])
    assert p.returncode == 2
    assert "--allow-unverified" in p.stderr


def test_tamper_pairing_rc2(tmp_path):
    inp = make_inputs(tmp_path)
    m = make_manifest(tmp_path, inp, {"shift": 0})
    obj = json.loads(m.read_text())
    obj["pairing"]["shift"] = 7
    m.write_text(json.dumps(obj))
    p = run("check", "--manifest", m, "--fm2", inp["fm2"], "--inputlog", inp["inputlog"],
            "--emu", inp["emu"], "--rust", inp["rust"])
    assert p.returncode == 2
    assert "run_id" in p.stderr


def test_tamper_hash_rc2(tmp_path):
    inp = make_inputs(tmp_path)
    m = make_manifest(tmp_path, inp)
    inp["emu"].write_text("\n".join(json.dumps({"f": i}) for i in range(4)) + "\n")
    p = run("check", "--manifest", m, "--fm2", inp["fm2"], "--inputlog", inp["inputlog"],
            "--emu", inp["emu"], "--rust", inp["rust"])
    assert p.returncode == 2


def test_allow_unverified_prints_warning(tmp_path):
    inp = make_inputs(tmp_path)
    m = make_manifest(tmp_path, inp)
    p = run("check", "--manifest", m, "--allow-unverified")
    assert p.returncode == 0, p.stderr
    assert "不得写进基线" in p.stderr


def test_alias_raw_dump(tmp_path):
    inp = make_inputs(tmp_path)
    m = make_manifest(tmp_path, inp)
    p = run("check", "--manifest", m, "--fm2", inp["fm2"], "--inputlog", inp["inputlog"],
            "--raw", inp["emu"], "--dump", inp["rust"])
    assert p.returncode == 0, p.stderr
