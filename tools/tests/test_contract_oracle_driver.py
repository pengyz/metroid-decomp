from __future__ import annotations

import sys, json, hashlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import oracle_adapter as A  # noqa: E402
from contract import oracle_driver as D  # noqa: E402
from contract import schema  # noqa: E402


def _scenario(sc_id):
    _, sc, _ = schema.load_manifests(ROOT / "data" / "contract")
    return next(s for s in sc["scenarios"] if s["id"] == sc_id)


def test_capture_addresses_cover_fields_and_detectors():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    addrs = A.capture_addresses(obs)
    for a in (0x001D, 0x001F, 0x005A, 0x0074, 0x0106, 0x0107, 0x0300, 0x030D,
              0x030E, 0x0653, 0x0654, 0x0655, 0x03D0, 0x03E0, 0x03F0, 0x6872,
              0x6883, 0x6886, 0x6AF4):
        assert a in addrs
    assert addrs == sorted(set(addrs))


def test_prepare_case_with_pre_roll_shifts_whole_timeline():
    sc = dict(_scenario("boot-title-start"))
    inp0 = D.prepare_capture_inputs(sc, repo_root=ROOT, data_dir=ROOT / "data" / "contract")
    sc2 = dict(sc)
    sc2["oracle_alignment"] = {"pre_roll_frames": 2, "evidence": "test"}
    inp2 = D.prepare_capture_inputs(sc2, repo_root=ROOT, data_dir=ROOT / "data" / "contract")
    assert inp0.base_raw == 0 and inp2.base_raw == 2
    assert inp0.frames == inp2.frames == 1610
    assert inp2.total_raw_frames == 1612
    assert set(inp2.joy) == {f + 2 for f in inp0.joy}
    assert {f["frame"] for f in inp2.fixtures} == {f["frame"] + 2 for f in inp0.fixtures}
    assert inp2.local_frame(3) == 1


def test_prepare_movie_slice_replays_prefix_and_keeps_pre_roll_zero():
    sc = {"id": "m", "tier": "T2", "profile": "fidelity",
          "input": {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog",
                    "start_frame": 2, "end_frame": 20},
          "observe_fields": ["flow.mode"], "observe_events": ["game_mode_changed"],
          "checkpoints": [20], "tolerance_ids": []}
    inp = D.prepare_capture_inputs(sc, repo_root=ROOT, data_dir=ROOT / "data" / "contract")
    assert inp.base_raw == 1 and inp.frames == 19 and inp.pre_roll == 0
    assert inp.total_raw_frames == 20
    # 前缀 1 也包含在内；整表输入必须过滤到 1..end（不补零、不带 end 之后的按键）
    assert inp.joy and {8, 17} <= set(inp.joy) and max(inp.joy) <= 20
    assert inp.local_frame(2) == 1 and inp.local_frame(20) == 19
    bad = json.loads(json.dumps(sc))
    bad["oracle_alignment"] = {"pre_roll_frames": 1, "evidence": "x"}
    try:
        D.prepare_capture_inputs(bad, repo_root=ROOT, data_dir=ROOT / "data" / "contract")
    except ValueError:
        pass
    else:
        raise AssertionError("movie_slice 非零 pre_roll 必须 fail-loud")


def test_capture_lua_is_sparse_and_emits_local_frames_after_base_raw():
    inp = D.CaptureInputs(joy={3: 0x08}, joy2={}, fixtures=[], base_raw=2, frames=4, pre_roll=2)
    lua = D.build_capture_lua(inp, [0x001D, 0x0010], "Z:\\tmp\\r.jsonl")
    assert "local frames=6" in lua
    assert "press[#press+1]={f=3,b={up=true}}" in lua
    assert lua.index("addrs[#addrs+1]=0x0010") < lua.index("addrs[#addrs+1]=0x001d")
    assert "if f > 2 and f <= 6 then" in lua
    assert "f=3,b={up=true}" in lua
    assert "f=1,b=" not in lua and "f=2,b=" not in lua
    assert 'string.format(\'"f":%d\', f - 2)' in lua
    # 预热帧 1..2 不应用 fixture/输入：press/fx 只含 raw>=3


def test_capture_oracle_raw_only_removes_stale_stream(monkeypatch, tmp_path):
    inp = D.CaptureInputs(joy={}, joy2={}, fixtures=[], base_raw=0, frames=1, pre_roll=0)
    monkeypatch.setattr(D, "prepare_capture_inputs", lambda *a, **k: inp)
    raw_path = tmp_path / "raw" / "oracle.raw.jsonl"

    def fake_run(_lua, **_kwargs):
        raw_path.parent.mkdir(parents=True, exist_ok=True)
        raw_path.write_text(json.dumps({"f": 1, "v": {"001d": 1}}) + "\n", encoding="utf-8")

    monkeypatch.setattr(D, "run_fceux_lua", fake_run)
    (tmp_path / "oracle.jsonl").write_text("stale", encoding="utf-8")
    out = D.capture_oracle("boot-title-start", out_dir=tmp_path, raw_only=True)
    assert out == raw_path
    assert not (tmp_path / "oracle.jsonl").exists()


def test_read_raw_jsonl_roundtrip(tmp_path):
    p = tmp_path / "r.jsonl"
    p.write_text(json.dumps({"f": 1, "v": {"0010": 16, "0020": 52, "030d": 32}}) + "\n",
                 encoding="utf-8")
    raws = D.read_raw_jsonl(p)
    assert len(raws) == 1 and raws[0].frame == 1
    assert raws[0].read_u8(0x10) == 0x10 and raws[0].read_u8(0x030D) == 0x20
    assert raws[0].wram == {}


def test_read_raw_jsonl_rejects_malformed_records(tmp_path):
    cases = [
        '{"v": {"0010": 1}}\n',
        '{"f": 1}\n',
        '{"f": "1", "v": {"0010": 1}}\n',
        '{"f": 1, "v": [1]}\n',
        '{"f": 1, "v": {"zzzz": 1}}\n',
        '{"f": 1, "v": {"0010": 300}}\n',
        '{"f": 0, "v": {}}\n',
        "not json\n",
    ]
    for i, text in enumerate(cases):
        p = tmp_path / f"bad{i}.jsonl"
        p.write_text(text, encoding="utf-8")
        try:
            D.read_raw_jsonl(p)
        except (ValueError, json.JSONDecodeError):
            pass
        else:
            raise AssertionError(f"非法 raw 记录必须报错: {text!r}")


def test_run_fceux_lua_converts_missing_fceux_systemexit_to_runtime_error(monkeypatch, tmp_path):
    import fceux_capture

    rom = tmp_path / "rom" / "Metroid (USA).nes"
    rom.parent.mkdir(parents=True)
    rom.write_bytes(b"fake-rom")
    monkeypatch.setattr(D, "ROM_SHA256", hashlib.sha256(b"fake-rom").hexdigest())

    def raise_systemexit(_override):
        raise SystemExit("找不到 FCEUX 2.2.3（用 --fceux 指定）")

    monkeypatch.setattr(fceux_capture, "_find_fceux", raise_systemexit)
    try:
        D.run_fceux_lua("local x = 1", repo_root=tmp_path)
    except RuntimeError as exc:
        assert "FCEUX" in str(exc)
    else:
        raise AssertionError("缺 FCEUX 应转 RuntimeError")


def test_provisions_are_shifted_by_pre_roll_and_mapped_to_fixtures():
    sc = dict(_scenario("boot-title-start"))
    sc["oracle_alignment"] = {"pre_roll_frames": 2, "evidence": "test"}
    sc["provisions"] = [
        {"frame": 10, "name": "gear", "value": 165},
        {"frame": 11, "name": "missiles", "value": 5},
        {"frame": 12, "name": "max_missiles", "value": 10},
        {"frame": 13, "name": "health", "value": 300},
        {"frame": 14, "name": "missile_mode", "value": 1},
    ]
    inp = D.prepare_capture_inputs(sc, repo_root=ROOT, data_dir=ROOT / "data" / "contract")
    got = [(f["frame"], int(str(f["addr"]), 16), int(str(f["value"]), 16)) for f in inp.fixtures]
    assert got == [
        (12, 0x6878, 0xA5),
        (13, 0x6879, 0x05),
        (14, 0x687A, 0x0A),
        (15, 0x0106, 0x00),
        (15, 0x0107, 0x03),
        (16, 0x010E, 0x01),
    ]
    assert all(f.get("source") == "provision" for f in inp.fixtures)


def test_provision_fixtures_placement_aligns_samus_page_to_room_page():
    # 放置组把 Samus.hi 对齐目标房页 1（`ToggleSamusHi 07:E249` 语义），
    # 否则玩家与房间敌人/实体分处两页（Samus 不绘制、子弹/接触不命中）。
    sc = {
        "id": "t",
        "provisions": [
            {"frame": 5, "name": "room", "value": 21},
            {"frame": 5, "name": "map_x", "value": 16},
            {"frame": 5, "name": "map_y", "value": 11},
            {"frame": 5, "name": "player_x", "value": 64},
            {"frame": 5, "name": "player_y", "value": 176},
        ],
    }
    fx = D.provision_fixtures(sc, pre_roll=0)
    page_writes = [e for e in fx if e["addr"] == "0x030c"]
    assert len(page_writes) == 2
    assert all(e["value"] == "0x01" for e in page_writes)
    # 不带 room 的 player_x/player_y 仍写页 0（不触发滚屏）
    bare = {"id": "t", "provisions": [{"frame": 5, "name": "player_x", "value": 64}]}
    bare_fx = D.provision_fixtures(bare, pre_roll=0)
    assert [e["value"] for e in bare_fx if e["addr"] == "0x030c"] == ["0x00"]


def test_provision_is_appended_after_dsl_fixture_on_same_frame(tmp_path):
    case = tmp_path / "cases" / "test.txt"
    case.parent.mkdir(parents=True)
    case.write_text(
        "name ptest\nframes 30\nsnapshot none\nfixture 5 6878 AA evolving\nendFrame 30\n",
        encoding="utf-8",
    )
    sc = {
        "id": "p-order",
        "input": {"kind": "scenario_case", "file": "cases/test.txt",
                  "start_frame": 1, "end_frame": 30},
        "oracle_alignment": {"pre_roll_frames": 2, "evidence": "test"},
        "provisions": [{"frame": 5, "name": "gear", "value": 0x55}],
    }
    inp = D.prepare_capture_inputs(sc, repo_root=tmp_path)
    gear = [f for f in inp.fixtures if int(str(f["addr"]), 16) == 0x6878]
    assert [(f["frame"], int(str(f["value"]), 16)) for f in gear] == [(7, 0xAA), (7, 0x55)]
    assert gear[0].get("source") != "provision" and gear[1]["source"] == "provision"


def test_movie_slice_rejects_provisions():
    sc = dict(_scenario("t1-any-6725m"))
    sc["provisions"] = [{"frame": 10, "name": "gear", "value": 1}]
    try:
        D.prepare_capture_inputs(sc, repo_root=ROOT, data_dir=ROOT / "data" / "contract")
    except ValueError as exc:
        assert "provisions" in str(exc)
    else:
        raise AssertionError("movie_slice 含非空 provisions 应报错")


def test_capture_lua_emits_reset_commands_before_joypad_and_frame():
    inp = D.CaptureInputs(
        joy={2: 0x41}, joy2={}, fixtures=[], base_raw=0, frames=3, pre_roll=0,
        commands={1: 1, 3: 2},
    )
    lua = D.build_capture_lua(inp, [0x001D], "Z:\\tmp\\r.jsonl")
    assert 'cmds[#cmds+1]={f=1,a="soft"}' in lua
    assert 'cmds[#cmds+1]={f=3,a="hard"}' in lua
    assert lua.index("emu.softreset()") < lua.index("joypad.set(1") < lua.index("emu.frameadvance()")
    assert "if c.a==\"hard\" then emu.poweron() else emu.softreset() end" in lua


def test_provision_fixtures_statue_status_writes_687b_687c():
    sc = {
        "id": "t",
        "provisions": [
            {"frame": 5, "name": "kraid_status", "value": 1},
            {"frame": 5, "name": "ridley_status", "value": 2},
        ],
    }
    fixtures = D.provision_fixtures(sc, pre_roll=2)
    assert [(f["addr"], f["value"]) for f in fixtures] == [
        ("0x687b", "0x01"),
        ("0x687c", "0x02"),
    ]
    for name, bad in (("kraid_status", -1), ("kraid_status", 256), ("ridley_status", 256)):
        try:
            D.provision_fixtures(
                {"id": "t", "provisions": [{"frame": 5, "name": name, "value": bad}]},
                pre_roll=0,
            )
            raise AssertionError(f"expected ValueError for {name}={bad}")
        except ValueError:
            pass


def test_provision_fixtures_door_entry_status_writes_0056():
    sc = {
        "id": "t",
        "provisions": [{"frame": 5, "name": "door_entry_status", "value": 0}],
    }
    assert D.provision_fixtures(sc, pre_roll=2) == [
        {
            "frame": 7,
            "addr": "0x0056",
            "value": "0x00",
            "persistence": "invariant",
            "source": "provision",
        }
    ]
    sc5 = {
        "id": "t",
        "provisions": [{"frame": 5, "name": "door_entry_status", "value": 5}],
    }
    assert D.provision_fixtures(sc5, pre_roll=0)[0]["value"] == "0x05"
    bad_cases = [
        [{"frame": 5, "name": "door_entry_status", "value": 6}],
        [
            {"frame": 5, "name": "room", "value": 21},
            {"frame": 5, "name": "map_x", "value": 16},
            {"frame": 5, "name": "map_y", "value": 11},
            {"frame": 5, "name": "door_entry_status", "value": 0},
        ],
    ]
    for bad in bad_cases:
        try:
            D.provision_fixtures({"id": "t", "provisions": bad}, pre_roll=0)
            raise AssertionError(f"expected ValueError for {bad}")
        except ValueError:
            pass

def test_provision_fixtures_area_switch_writes_bank_and_pointers():
    sc = {"id": "t", "provisions": [{"frame": 5, "name": "area", "value": 1}]}
    fx = D.provision_fixtures(sc, pre_roll=2)
    by_addr = {}
    for e in fx:
        by_addr.setdefault(e["addr"], []).append(e)
    assert all(e["frame"] == 7 for e in fx)
    assert by_addr["0x0074"][0]["value"] == "0x11"
    assert by_addr["0x0024"][0]["value"] == "0x03"
    pointers = "".join(
        by_addr[f"0x{a:04x}"][0]["value"][2:] for a in range(0x3B, 0x49)
    )
    assert pointers == "1ba277a2ecae649c649d789dda9b"
    assert by_addr["0x0097"][0]["value"] == "0x00"
    assert by_addr["0x00de"][0]["value"] == "0x00"
    assert by_addr["0x6af4"][0]["value"] == "0x00"
    assert by_addr["0x6bf3"][0]["value"] == "0x00"
    assert by_addr["0x0092"][0]["value"] == "0x00"
    for a in range(0x77F8, 0x77FE):
        assert by_addr[f"0x{a:04x}"][0]["value"] == "0x00"
    assert len([e for e in fx if 0x0097 <= int(e["addr"], 16) <= 0x00DE]) == 0x48
    assert len([e for e in fx if 0x6AF4 <= int(e["addr"], 16) <= 0x6BF3]) == 256
    # 其余区域（area 2/3/4）的 BankSwitchPending 与指针取自 BankTable/ROM。
    for area, bank_pending in ((2, "0x05"), (3, "0x04"), (4, "0x06")):
        fxa = D.provision_fixtures(
            {"id": "t", "provisions": [{"frame": 5, "name": "area", "value": area}]},
            pre_roll=0,
        )
        d = {e["addr"]: e["value"] for e in fxa}
        assert d["0x0074"] == f"0x{0x10 | area:02x}"
        assert d["0x0024"] == bank_pending
        assert d["0x003b"] == {
            2: "0xd5", 3: "0xd1", 4: "0x7f"
        }[area]
    for bad in (-1, 5):
        try:
            D.provision_fixtures(
                {"id": "t", "provisions": [{"frame": 5, "name": "area", "value": bad}]},
                pre_roll=0,
            )
            raise AssertionError(f"expected ValueError for area={bad}")
        except ValueError:
            pass

