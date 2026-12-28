import importlib.util
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))


def _load(name, rel):
    spec = importlib.util.spec_from_file_location(name, ROOT / rel)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def test_scan_is_reproducible_and_classified():
    m = _load("mesen_refs", "tools/mesen_refs.py")
    a = m.scan(ROOT)
    b = m.scan(ROOT)
    assert a and len(a) == len(b)
    assert a == b
    cats = {r["category"] for r in a}
    assert {"docs_findings", "docs_spec", "tooling"} <= cats
    assert all(set(r) == {"file", "line", "category"} for r in a)


def test_retired_runner_classified():
    m = _load("mesen_refs", "tools/mesen_refs.py")
    refs = m.scan(ROOT)
    files = {r["file"] for r in refs if r["category"] == "retired_runner"}
    assert "tools/scenario_run.py" in files
    # tas_replay_diff.py 已随 Task 8（2026-12-29）退役删除。


def test_authenticity_oracle_is_fail_closed(monkeypatch):
    auth = _load("tas_authenticity", "tools/tas_authenticity.py")
    monkeypatch.setattr(auth, "_FCEUX_CANDIDATES", (Path("no/such/fceux.exe"),))
    monkeypatch.delenv("METROID_ORACLE", raising=False)
    try:
        auth.resolve_oracle(ROOT)
    except auth.AuthError as e:
        assert "Mesen2 已退役" in str(e)
    else:
        raise AssertionError("expected AuthError")


def test_accuracycoin_requires_explicit_mesen(monkeypatch):
    import subprocess
    r = subprocess.run([sys.executable, str(ROOT / "tools/oracle/accuracycoin/run_accuracycoin.py")],
                       capture_output=True, text=True)
    assert r.returncode != 0
    assert "Mesen2 已退役" in (r.stdout + r.stderr)
