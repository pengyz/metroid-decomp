#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""阶段 1 Task 1：architecture-boundary 门禁与 dependency-direction 更新测试。"""
from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent.parent


def _load(name: str, rel: str):
    spec = importlib.util.spec_from_file_location(name, ROOT / rel)
    mod = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(mod)
    return mod


arch = _load("architecture_boundary_ut", "gates/architecture_boundary.py")
gates_cli = _load("gates_cli_arch_boundary_ut", "gates/cli.py")


def _write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def _write_allowlist(root: Path, entries: list[dict] | None = None) -> None:
    data = {"schema": arch.ALLOWLIST_SCHEMA, "entries": entries or []}
    _write(root / arch.ALLOWLIST_REL, json.dumps(data, ensure_ascii=False, indent=2) + "\n")


def _strict_lib(root: Path, rel: str, body: str) -> None:
    _write(root / rel, body)


def test_scan_ignores_comments_and_strings_but_hits_code_identifiers(tmp_path: Path) -> None:
    _write_allowlist(tmp_path)
    arch.write_baseline(tmp_path)
    body = (
        "// ppu vram\n"
        "/* nested /* apu */ bank */\n"
        "const S: &str = \"ppu vram\";\n"
        "const T: &str = r#\"wram\"#;\n"
        "const C: char = 'n';\n"
        "fn f() { let vram = 1; }\n"
    )
    _strict_lib(tmp_path, "crates/game-domain/src/lib.rs", body)
    report = arch.evaluate_architecture_boundary(tmp_path)
    assert report["state"] == "FAIL"
    hits = report["hits"]["strict"]
    assert [(h["path"], h["kind"], h["value"], h["count"]) for h in hits] == [
        ("crates/game-domain/src/lib.rs", "identifier", "vram", 1)
    ]
    assert len(report["problems"]) == 1 and "vram" in report["problems"][0]


def test_hex_address_ranges(tmp_path: Path) -> None:
    _write_allowlist(tmp_path)
    arch.write_baseline(tmp_path)
    body = (
        "fn f() {\n"
        "    let a = 0x0400;\n"
        "    let b = 0x6000;\n"
        "    let c = 0xFFFF;\n"
        "    let d = 0x1_0002;\n"
        "    let e = 0x10000;\n"
        "    let g = 1024;\n"
        "}\n"
    )
    _strict_lib(tmp_path, "crates/game-rules-nes/src/lib.rs", body)
    report = arch.evaluate_architecture_boundary(tmp_path)
    assert report["state"] == "FAIL"
    values = sorted(h["value"] for h in report["hits"]["strict"] if h["kind"] == "hex")
    assert values == ["0x0400", "0x6000", "0xFFFF"]
    assert report["counts"]["strict"] == 3


def test_strict_dir_hit_fails(tmp_path: Path) -> None:
    _write_allowlist(tmp_path)
    arch.write_baseline(tmp_path)
    empty = arch.evaluate_architecture_boundary(tmp_path)
    assert empty["state"] == "PASS" and empty["problems"] == []

    _strict_lib(tmp_path, "crates/game-render/src/lib.rs", "pub fn f() { let ppu = 1; }\n")
    _strict_lib(tmp_path, "crates/game-engine/src/lib.rs", "pub fn g() { let vram = 1; }\n")
    report = arch.evaluate_architecture_boundary(tmp_path)
    assert report["state"] == "FAIL"
    assert any("严格目录命中" in p and "ppu" in p for p in report["problems"])
    assert any("严格目录命中" in p and "vram" in p and "game-engine" in p for p in report["problems"])


def test_legacy_baseline_count_must_not_increase(tmp_path: Path) -> None:
    _write_allowlist(tmp_path)
    legacy = tmp_path / "crates/game-platform/src/lib.rs"
    _write(legacy, "fn f() { let ppu = 1; }\n")
    arch.write_baseline(tmp_path)

    one = arch.evaluate_architecture_boundary(tmp_path)
    assert one["state"] == "PASS"

    _write(legacy, "fn f() { let ppu = 1; let ppu2 = 2; }\n")
    up = arch.evaluate_architecture_boundary(tmp_path)
    assert up["state"] == "FAIL"
    assert any("计数上涨" in p for p in up["problems"])

    _write(legacy, "fn f() { let ppu = 1; }\n")
    assert arch.evaluate_architecture_boundary(tmp_path)["state"] == "PASS"

    new_path = tmp_path / "crates/game-shell/new_hit/src/lib.rs"
    _write(new_path, "fn f() { let vram = 1; }\n")
    new_hit = arch.evaluate_architecture_boundary(tmp_path)
    assert new_hit["state"] == "FAIL"
    assert any("新增命中" in p and "new_hit" in p for p in new_hit["problems"])

    _write_allowlist(tmp_path, [{
        "path": "crates/game-shell/new_hit/src/lib.rs",
        "kind": "identifier",
        "value": "vram",
        "reason": "non-address domain constant fixture",
        "evidence": "tools/tests/test_architecture_boundary.py",
    }])
    assert arch.evaluate_architecture_boundary(tmp_path)["state"] == "PASS"


def test_cargo_subtable_dependency_edge_is_read(tmp_path: Path) -> None:
    def manifest(name: str, body: str) -> Path:
        p = tmp_path / "crates" / name / "Cargo.toml"
        _write(p, f'[package]\nname = "{name}"\nversion = "0.1.0"\n{body}')
        return p

    data_mf = manifest("game-data", "[dependencies]\n")
    sim_mf = manifest("game-rules-nes", '[dependencies.game-data]\npath = "../game-data"\n')
    pkg, deps = gates_cli._cargo_manifest_edges(sim_mf)
    assert pkg == "game-rules-nes"
    assert deps == [("game-data", "dependencies", (tmp_path / "crates/game-rules-nes").as_posix())]

    ok = gates_cli.evaluate_dependency_direction(tmp_path)
    assert ok["state"] == "PASS" and ok["counts"]["violations"] == 0
    assert ok["counts"]["edges"] == 1 and ok["counts"]["path_edges"] == 1

    manifest("game-rules-nes", '[dependencies.game-core]\npath = "../game-core"\n')
    bad = gates_cli.evaluate_dependency_direction(tmp_path)
    assert bad["state"] == "RED" and bad["counts"]["violations"] == 1

    # game-render-nes may depend on game-data after the charter §3.2 alignment fix.
    data_mf2 = manifest("game-data", "[dependencies]\n")
    nes_mf = manifest("game-render-nes", '[dependencies.game-data]\npath = "../game-data"\n')
    _write(tmp_path / "crates/game-rules-nes/Cargo.toml",
           '[package]\nname = "game-rules-nes"\nversion = "0.1.0"\n[dependencies]\n')
    aligned = gates_cli.evaluate_dependency_direction(tmp_path)
    assert aligned["state"] == "PASS" and aligned["counts"]["violations"] == 0
    assert data_mf.exists() and data_mf2.exists() and nes_mf.exists()


def test_baseline_and_allowlist_schema(tmp_path: Path) -> None:
    with pytest.raises(FileNotFoundError):
        arch.load_baseline(tmp_path / arch.BASELINE_REL)

    base = arch.write_baseline(tmp_path)
    assert arch.load_baseline(base) == {}
    data = json.loads(base.read_text(encoding="utf-8"))

    def bad_base(mutator) -> None:
        d = json.loads(json.dumps(data))
        mutator(d)
        base.write_text(json.dumps(d), encoding="utf-8")
        with pytest.raises(ValueError):
            arch.load_baseline(base)

    bad_base(lambda d: d.pop("schema"))
    bad_base(lambda d: d.__setitem__("schema", "wrong"))
    bad_base(lambda d: d.__setitem__("snapshot", ""))
    bad_base(lambda d: d.__setitem__("entries", {}))
    bad_base(lambda d: d.__setitem__("entries", [
        {"path": "crates/game-data/src/x.rs", "kind": "identifier", "value": "ppu", "count": 0}]))
    bad_base(lambda d: d.__setitem__("entries", [
        {"path": "crates/game-data/src/x.rs", "kind": "identifier", "value": "ppu", "count": True}]))
    bad_base(lambda d: d.__setitem__("entries", [
        {"path": "crates/game-data/src/x.rs", "kind": "identifier", "value": "ppu", "count": 1},
        {"path": "crates/game-data/src/x.rs", "kind": "identifier", "value": "ppu", "count": 1}]))
    bad_base(lambda d: d.__setitem__("entries", [
        {"path": "crates/game-data/src/x.rs", "kind": "bad", "value": "ppu", "count": 1}]))

    allow_path = tmp_path / arch.ALLOWLIST_REL
    assert arch.load_allowlist(allow_path) == set()

    def bad_allow(obj) -> None:
        allow_path.write_text(json.dumps(obj), encoding="utf-8")
        with pytest.raises(ValueError):
            arch.load_allowlist(allow_path)

    bad_allow({"schema": "wrong", "entries": []})
    bad_allow({"schema": arch.ALLOWLIST_SCHEMA, "entries": {}})
    bad_allow({"schema": arch.ALLOWLIST_SCHEMA, "entries": [{
        "path": "a", "kind": "bad", "value": "ppu", "reason": "r", "evidence": "e"}]})
    bad_allow({"schema": arch.ALLOWLIST_SCHEMA, "entries": [{
        "path": "a", "kind": "identifier", "value": "ppu", "reason": "", "evidence": "e"}]})
    bad_allow({"schema": arch.ALLOWLIST_SCHEMA, "entries": [{
        "path": "a", "kind": "identifier", "value": "ppu", "reason": "", "evidence": "e"}]})
    bad_allow({"schema": arch.ALLOWLIST_SCHEMA, "entries": [{
        "path": "a", "kind": "identifier", "value": "ppu", "reason": "r"}]})
    _write_allowlist(tmp_path, [])
    assert arch.load_allowlist(allow_path) == set()


def test_gate_registered_in_cli() -> None:
    entries = [e for e in gates_cli.GATES if e[0] == "architecture-boundary"]
    assert len(entries) == 1
    name, readme_state, command, _summary, runner = entries[0]
    assert name == "architecture-boundary" and command == "check"
    assert readme_state == "启用（阶段 1）"
    verdict, detail = runner()
    assert verdict == gates_cli.PASS and "strict_hits=0" in detail
