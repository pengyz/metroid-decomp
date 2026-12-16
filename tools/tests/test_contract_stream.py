from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import schema  # noqa: E402


def input_sha(scenario):
    return hashlib.sha256((ROOT / scenario["input"]["file"]).read_bytes()).hexdigest()


def scenario(n=3):
    return {
        "id": "t0",
        "tier": "T2",
        "observe_fields": ["flow.mode"],
        "observe_events": ["game_mode_changed"],
        "checkpoints": [n],
        "tolerance_ids": [],
        "input": {
            "kind": "movie_slice",
            "file": "movies/eien86-6725M.inputlog",
            "start_frame": 1,
            "end_frame": n,
        },
    }


def header(obs, sc, **kw):
    inp = sc["input"]
    base = {
        "kind": "header",
        "schema_version": "presentation-contract-v1",
        "scenario": sc["id"],
        "profile": "fidelity",
        "emitter": {"kind": "oracle", "tool": "fceux-2.2.3", "build": "capture-v1"},
        "input": {
            "source": inp["kind"],
            "file": inp["file"],
            "sha256": input_sha(sc),
            "start_frame": inp["start_frame"],
            "end_frame": inp["end_frame"],
        },
        "frames": inp["end_frame"] - inp["start_frame"] + 1,
        "alignment": {"pre_roll_frames": 0},
        "mapping_version": obs["mapping_version"],
    }
    base.update(kw)
    return base


def frames(n=3):
    return [
        {
            "kind": "frame",
            "frame": f,
            "state": {"flow.mode": "title"},
            "events": [],
        }
        for f in range(1, n + 1)
    ]


def test_read_stream_roundtrip(tmp_path):
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = scenario()
    h = header(obs, sc)
    fs = frames()
    path = tmp_path / "stream.jsonl"
    path.write_text(
        "\n".join(schema.canonical_json(x) for x in [h, *fs]) + "\n",
        encoding="utf-8",
    )
    rh, rf = schema.read_stream(path)
    assert rh == h
    assert rf == fs


def test_read_stream_errors(tmp_path):
    bad = tmp_path / "bad.jsonl"
    bad.write_text("", encoding="utf-8")
    with pytest.raises(schema.StreamError):
        schema.read_stream(bad)
    bad.write_text("not json\n", encoding="utf-8")
    with pytest.raises(schema.StreamError):
        schema.read_stream(bad)
    bad.write_text(json.dumps({"kind": "frame", "frame": 1}) + "\n", encoding="utf-8")
    with pytest.raises(schema.StreamError):
        schema.read_stream(bad)
    bad.write_text(
        json.dumps({"kind": "header"}) + "\n" + json.dumps({"kind": "wat"}) + "\n",
        encoding="utf-8",
    )
    with pytest.raises(schema.StreamError):
        schema.read_stream(bad)


def test_validate_stream_accepts_extra_fields_and_events():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = scenario()
    h = header(obs, sc)
    fs = frames()
    fs[0]["state"]["player.position_x"] = 42
    fs[0]["events"].append({"type": "sfx_triggered", "data": {"channel": 1}})
    assert schema.validate_stream(h, fs, sc, obs) == []


def test_validate_stream_frame_structure_errors():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = scenario()
    h = header(obs, sc)
    fs = frames()
    fs[1]["frame"] = 1  # 重复帧号
    assert schema.validate_stream(h, fs, sc, obs)
    fs = frames()
    fs[0]["state"]["bad"] = [1, 2]  # 非标量
    assert schema.validate_stream(h, fs, sc, obs)
    fs = frames()
    fs[0]["events"] = [{"type": "x", "data": "not a dict"}]
    assert schema.validate_stream(h, fs, sc, obs)
    fs = frames()
    fs[0]["events"] = [{"type": "", "data": {}}]
    assert schema.validate_stream(h, fs, sc, obs)
    fs = frames()
    assert schema.validate_stream(h, fs[:2], sc, obs)  # 帧数不足


def test_validate_stream_header_errors():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = scenario()
    fs = frames()
    good = header(obs, sc)
    assert schema.validate_stream(good, fs, sc, obs) == []
    assert schema.validate_stream(
        dict(good, emitter={"kind": "bogus", "tool": "x", "build": "y"}), fs, sc, obs
    )
    assert schema.validate_stream(dict(good, mapping_version="0" * 64), fs, sc, obs)
    assert schema.validate_stream(dict(good, frames=99), fs, sc, obs)
    bad_input = dict(good["input"], source="scenario_case")
    assert schema.validate_stream(dict(good, input=bad_input), fs, sc, obs)
    bad_sha = dict(good["input"], sha256="0" * 64)
    assert schema.validate_stream(dict(good, input=bad_sha), fs, sc, obs)
    assert schema.validate_stream(
        dict(good, alignment={"pre_roll_frames": 1}), fs, sc, obs
    )
    assert schema.validate_stream(
        dict(good, alignment={"pre_roll_frames": 0, "extra": 1}), fs, sc, obs
    )
    assert schema.validate_stream(
        dict(good, schema_version="presentation-contract-v0"), fs, sc, obs
    )


def test_stream_sha256_is_deterministic_and_canonical():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = scenario()
    h = header(obs, sc)
    fs = frames()
    s1 = schema.stream_sha256(h, fs)
    fs2 = [dict(fr, state={"flow.mode": "title"}) for fr in frames()]
    assert schema.stream_sha256(h, fs2) == s1
    fs3 = frames()
    fs3[0]["state"]["flow.mode"] = "game"
    assert schema.stream_sha256(h, fs3) != s1


def test_read_stream_wraps_io_and_encoding_errors(tmp_path):
    with pytest.raises(schema.StreamError):
        schema.read_stream(tmp_path / "missing.jsonl")
    bad = tmp_path / "bad_utf8.jsonl"
    bad.write_bytes(b"\xff\xfe\x00")
    with pytest.raises(schema.StreamError):
        schema.read_stream(bad)


def test_validate_stream_rejects_bool_or_float_frame_fields():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = scenario(1)
    fs = frames(1)
    good = header(obs, sc)
    assert schema.validate_stream(good, fs, sc, obs) == []
    for bad in (True, 1.0):
        assert schema.validate_stream(dict(good, frames=bad), fs, sc, obs)
        assert schema.validate_stream(
            dict(good, input=dict(good["input"], start_frame=bad)), fs, sc, obs
        )
        assert schema.validate_stream(
            dict(good, input=dict(good["input"], end_frame=bad)), fs, sc, obs
        )
    # 非 list 的 frames 不崩溃，返回结构化错误
    assert schema.validate_stream(good, None, sc, obs)
