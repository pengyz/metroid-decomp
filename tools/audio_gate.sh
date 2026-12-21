#!/usr/bin/env bash
# 音频可听断言门禁（#258）：三条 legacy 断言 / 现代音频+manifest 五组断言（JSON 6 条）一键复跑。
# 退出码 0=PASS / 1=断言失败 / 2=环境或输入错误。
# 用法：tools/audio_gate.sh [--kernel legacy|modern] [--json-out FILE]
#       legacy 默认使用 target/debug/game-shell-pc（game-oracle legacy 宿主）；
#       modern 默认使用 target/debug/game-contract（现代契约测试台二进制）。
#       OUT_DIR=/tmp/ag GAME_SHELL_BIN=... GAME_CONTRACT_BIN=... 可覆盖。
set -u
cd "$(dirname "$0")/.."
JSON_OUT=""
KERNEL="legacy"
while [ $# -gt 0 ]; do
  case "$1" in
    --json-out)
      if [ $# -lt 2 ]; then
        echo "[audio-gate] --json-out 需要一个文件路径" >&2
        exit 2
      fi
      JSON_OUT="$2"; shift 2 ;;
    --kernel)
      if [ $# -lt 2 ]; then
        echo "[audio-gate] --kernel 需要 legacy 或 modern" >&2
        exit 2
      fi
      KERNEL="$2"; shift 2 ;;
    *)
      echo "[audio-gate] 未知参数：$1（用法：tools/audio_gate.sh [--kernel legacy|modern] [--json-out FILE]）" >&2
      exit 2 ;;
  esac
done
case "$KERNEL" in
  legacy|modern) ;;
  *) echo "[audio-gate] 未知 kernel：$KERNEL（只支持 legacy 或 modern）" >&2; exit 2 ;;
esac
OUT=${OUT_DIR:-analysis/verify/258-gate}
mkdir -p "$OUT"
# 每次运行先清理本脚本产物，避免复用 OUT_DIR 时旧 WAV/JSONL 造成假 PASS。
rm -f "$OUT/region.script" "$OUT/region.wav" "$OUT/region.log" \
      "$OUT/jump.script" "$OUT/jump.wav" "$OUT/jump.log" "$OUT/jump.jsonl" \
      "$OUT/nojump.script" "$OUT/nojump.wav" "$OUT/nojump.log" "$OUT/nojump.jsonl" \
      "$OUT/pick.script" "$OUT/item.wav" "$OUT/item.log" \
      "$OUT/prov.wav" "$OUT/prov.log" "$OUT/prov.jsonl" \
      "$OUT/mapping_version.txt" "$OUT"/.assert-*.json
rm -rf "$OUT/s6-bgm-flow" "$OUT/s2-s1-bombs"

assert_files=(.assert-region.json .assert-jump.json .assert-item.json)

if [ "$KERNEL" = legacy ]; then
  BIN=${GAME_SHELL_BIN:-target/debug/game-shell-pc}
  if [ ! -x "$BIN" ]; then
    echo "[audio-gate] 找不到可执行文件：$BIN（先 cargo build -p game-oracle --bin game-shell-pc）" >&2
    exit 2
  fi

  # 1) 区域 BGM：从标题 START 进游戏，f520–700 应有持续音乐
  cat > "$OUT/region.script" <<'SCRIPT'
1-299 NONE
300-315 START
316-380 NONE
381-430 A
431-700 NONE
SCRIPT
  if ! "$BIN" --headless --script "$OUT/region.script" --frames 700 \
    --audio-dump "$OUT/region.wav" > "$OUT/region.log" 2>&1; then
    echo "[audio-gate] legacy region 生成失败（见 $OUT/region.log）" >&2; exit 2
  fi

  # 2) 跳跃音效：静音区域（missile-start）里 f600 起跳，f600–620 应有非零音
  printf '600-601 A\n602-700 NONE\n' > "$OUT/jump.script"
  if ! "$BIN" --headless --start-preset missile-start --script "$OUT/jump.script" \
    --frames 700 --audio-dump "$OUT/jump.wav" > "$OUT/jump.log" 2>&1; then
    echo "[audio-gate] legacy jump 生成失败（见 $OUT/jump.log）" >&2; exit 2
  fi

  # 3) 物品 BGM 回场：静音区域拾取导弹罐（poke 物品槽 + 实心块门），f820–1000 应仍有声
  printf '790-810 NONE\n811-1000 NONE\n' > "$OUT/pick.script"
  if ! "$BIN" --headless --start-preset missile-start --script "$OUT/pick.script" \
    --frames 1000 --audio-dump "$OUT/item.wav" \
    --poke 790:0x0748=9 --poke 790:0x0749=177 --poke 790:0x074A=106 \
    --poke 790:0x074B=0 --poke 790:0x62CD=255 > "$OUT/item.log" 2>&1; then
    echo "[audio-gate] legacy item 生成失败（见 $OUT/item.log）" >&2; exit 2
  fi

  rc=0
  python3 tools/audio_assert.py --wav "$OUT/region.wav" \
    --json-out "$OUT/.assert-region.json" \
    --assert "region_bgm@520-700:rms>=1000:nonzero>=0.8" || rc=1
  python3 tools/audio_assert.py --wav "$OUT/jump.wav" \
    --json-out "$OUT/.assert-jump.json" \
    --assert "jump_sfx@600-620:rms>=100:nonzero>=0.2" || rc=1
  python3 tools/audio_assert.py --wav "$OUT/item.wav" \
    --json-out "$OUT/.assert-item.json" \
    --assert "item_bgm_return@820-1000:rms>=300:nonzero>=0.5" || rc=1
else
  BIN=${GAME_CONTRACT_BIN:-target/debug/game-contract}
  if [ ! -x "$BIN" ]; then
    echo "[audio-gate] 找不到可执行文件：$BIN（先 cargo build -p game-contract）" >&2
    exit 2
  fi

  # modern 主入口为 game-contract：region/jump 走自然脚本，item 走 s6-bgm-flow 场景输入，
  # provisions 走 manifest 场景 s2-s1-bombs（gear=17 于 f800 注入），不依赖 legacy poke。
  cat > "$OUT/region.script" <<'SCRIPT'
1-299 NONE
300-315 START
316-380 NONE
381-430 A
431-700 NONE
SCRIPT
  # 跳跃音效：两次 START 进入游戏，等开场控制锁结束后在 f850 A 起跳；
  # 同时跑不加 A 的同脚本作为音频基线，用差分断言证明跳跃真的产生了可听增量。
  cat > "$OUT/jump.script" <<'SCRIPT'
1-309 NONE
310-311 START
312-349 NONE
350-351 START
352-849 NONE
850-851 A
852-900 NONE
SCRIPT
  cat > "$OUT/nojump.script" <<'SCRIPT'
1-309 NONE
310-311 START
312-349 NONE
350-351 START
352-900 NONE
SCRIPT
  if ! "$BIN" --headless --script "$OUT/region.script" --frames 700 \
    --audio-dump "$OUT/region.wav" > "$OUT/region.log" 2>&1; then
    echo "[audio-gate] modern region 生成失败（见 $OUT/region.log）" >&2; exit 2
  fi
  if ! "$BIN" --headless --script "$OUT/jump.script" --frames 900 \
    --audio-dump "$OUT/jump.wav" --audio-log "$OUT/jump.jsonl" > "$OUT/jump.log" 2>&1; then
    echo "[audio-gate] modern jump 生成失败（见 $OUT/jump.log）" >&2; exit 2
  fi
  if ! "$BIN" --headless --script "$OUT/nojump.script" --frames 900 \
    --audio-dump "$OUT/nojump.wav" --audio-log "$OUT/nojump.jsonl" > "$OUT/nojump.log" 2>&1; then
    echo "[audio-gate] modern nojump 生成失败（见 $OUT/nojump.log）" >&2; exit 2
  fi

  python3 - "$OUT" <<'PY'
import json
import pathlib
import sys
sys.path.insert(0, str(pathlib.Path("tools").resolve()))
from contract import inputs, schema

out = pathlib.Path(sys.argv[1])
obs = json.loads(pathlib.Path("data/contract/observation_map.json").read_text())
(out / "mapping_version.txt").write_text(schema.mapping_version(obs) + "\n", encoding="utf-8")
data = json.loads(pathlib.Path("data/contract/scenarios.json").read_text())
by_id = {s["id"]: s for s in data["scenarios"]}
for scenario_id in ("s6-bgm-flow", "s2-s1-bombs"):
    target = out / scenario_id
    target.mkdir(parents=True, exist_ok=True)
    inputs.write_case_sched(
        by_id[scenario_id],
        repo_root=pathlib.Path(".").resolve(),
        data_dir=pathlib.Path("data/contract").resolve(),
        out_dir=target,
    )
PY
  if [ -f "$OUT/mapping_version.txt" ]; then
    MV=$(cat "$OUT/mapping_version.txt")
    if ! "$BIN" --headless --tas-sched "$OUT/s6-bgm-flow/case.sched" --frames 2500 \
      --audio-dump "$OUT/item.wav" > "$OUT/item.log" 2>&1; then
      echo "[audio-gate] modern item 生成失败（见 $OUT/item.log）" >&2; exit 2
    fi
    if ! "$BIN" --headless --tas-sched "$OUT/s2-s1-bombs/case.sched" --frames 900 \
      --audio-dump "$OUT/prov.wav" \
      --contract-observe s2-s1-bombs --contract-out "$OUT/prov.jsonl" \
      --contract-mapping-version "$MV" --contract-build audio-gate \
      --contract-scenarios data/contract/scenarios.json > "$OUT/prov.log" 2>&1; then
      echo "[audio-gate] modern provisions 生成失败（见 $OUT/prov.log）" >&2; exit 2
    fi
  else
    echo "[audio-gate] 无法生成 modern 调度/映射版本" >&2
    exit 2
  fi

  rc=0
  python3 tools/audio_assert.py --wav "$OUT/region.wav" \
    --json-out "$OUT/.assert-region.json" \
    --assert "region_bgm@520-700:rms>=1000:nonzero>=0.8" || rc=1
  python3 tools/audio_assert.py --wav "$OUT/item.wav" \
    --json-out "$OUT/.assert-item.json" \
    --assert "item_bgm_return@1900-2100:rms>=300:nonzero>=0.5" || rc=1
  python3 tools/audio_assert.py --wav "$OUT/prov.wav" \
    --json-out "$OUT/.assert-prov.json" \
    --assert "provisions_bombs@805-900:rms>=500:nonzero>=0.5" || rc=1
  python3 - "$OUT/jump.wav" "$OUT/nojump.wav" "$OUT/jump.jsonl" "$OUT/nojump.jsonl" "$OUT/.assert-jump.json" <<'PY' || rc=1
import array
import json
import pathlib
import wave
import sys

def load_samples(path):
    with wave.open(path, "rb") as wav:
        channels = wav.getnchannels()
        width = wav.getsampwidth()
        rate = wav.getframerate()
        data = array.array("h")
        data.frombytes(wav.readframes(wav.getnframes()))
    assert channels == 1 and width == 2 and rate == 44100, (channels, width, rate)
    return data, rate

def frame_writes(path, lo, hi):
    out = []
    for line in pathlib.Path(path).read_text(encoding="utf-8").splitlines():
        obj = json.loads(line)
        if lo <= obj.get("frame", -1) <= hi:
            out.extend((obj["frame"], int(addr, 0), value) for addr, value in obj.get("writes", []))
    return out

jump, sr = load_samples(sys.argv[1])
nojump, sr2 = load_samples(sys.argv[2])
assert sr2 == sr and len(jump) == len(nojump)
lo, hi = 850 * 44100 // 60, 880 * 44100 // 60
a = jump[lo:hi]
b = nojump[lo:hi]
diff = [x - y for x, y in zip(a, b)]
diff_rms = (sum(v * v for v in diff) / len(diff)) ** 0.5
diff_nonzero = sum(v != 0 for v in diff) / len(diff)
jump_writes = frame_writes(sys.argv[3], 849, 852)
nojump_writes = frame_writes(sys.argv[4], 849, 852)
def jump_regs(writes):
    return [(f, a, v) for f, a, v in writes if a in (0x4000, 0x4001, 0x4002, 0x4003)]
required_jump = {(0x4000, 149), (0x4001, 140), (0x4002, 64), (0x4003, 185)}
jump_f850 = {(a, v) for f, a, v in jump_writes if f == 850}
base_f850 = {(a, v) for f, a, v in nojump_writes if f == 850}
has_jump_regs = required_jump <= jump_f850
has_base_regs = any(a in (0x4001, 0x4002, 0x4003) for a, _ in base_f850)
ok_wave = diff_rms >= 300 and diff_nonzero >= 0.5
ok_log = has_jump_regs and not has_base_regs
payload = {
    "pass": bool(ok_wave and ok_log),
    "asserts": [
        {"id": "jump_sfx_delta", "pass": bool(ok_wave),
         "detail": {"window": "850-880", "diff_rms": round(diff_rms, 2),
                    "diff_nonzero": round(diff_nonzero, 4), "threshold_rms": 300,
                    "threshold_nonzero": 0.5}},
        {"id": "jump_sfx_register_849_852", "pass": bool(ok_log),
         "detail": {"required_f850": sorted(required_jump),
                    "jump_f850_writes": sorted(jump_f850),
                    "nojump_f850_writes": sorted(base_f850)}},
    ],
}
pathlib.Path(sys.argv[5]).write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
print(f"[jump-delta] diff_rms={diff_rms:.2f} nonzero={diff_nonzero:.4f} jump_regs={has_jump_regs} base_regs={has_base_regs}")
raise SystemExit(0 if payload["pass"] else 1)
PY
  for name in .assert-region.json .assert-jump.json .assert-item.json .assert-prov.json; do
    path="$OUT/$name"
    if [ ! -f "$path" ] || ! python3 - "$path" <<'PY'
import json, sys
data = json.load(open(sys.argv[1], encoding="utf-8"))
assert data.get("pass") is True and all(a.get("pass") for a in data.get("asserts", []))
PY
    then rc=1; fi
  done
  python3 - "$OUT/prov.jsonl" "$OUT/.assert-provisions-manifest.json" <<'PY' || rc=1
import json, pathlib, sys
path = pathlib.Path(sys.argv[1])
ok = False
detail = "missing provisions probe"
if path.is_file():
    frames = {}
    events = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        obj = json.loads(line)
        if obj.get("kind") != "frame":
            continue
        frames[obj["frame"]] = obj.get("state", {})
        events[obj["frame"]] = [e.get("type") for e in obj.get("events", [])]
    ok = (
        frames.get(805, {}).get("player.gear") == 17
        and frames.get(811, {}).get("player.action") == "rolling"
        and "player_bomb_placed" in events.get(810, [])
    )
    detail = {"f805_gear": frames.get(805, {}).get("player.gear"),
              "f811_action": frames.get(811, {}).get("player.action"),
              "f810_events": events.get(810, [])}
out = pathlib.Path(sys.argv[2])
out.write_text(json.dumps({"asserts": [{"id": "provisions_manifest_gear17_bombs",
                                         "pass": ok, "detail": detail}]},
                           ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
raise SystemExit(0 if ok else 1)
PY
  if [ "$rc" = 0 ] && [ -f "$OUT/.assert-provisions-manifest.json" ]; then
    if ! python3 - "$OUT/.assert-provisions-manifest.json" <<'PY'
import json, sys
data = json.load(open(sys.argv[1], encoding="utf-8"))
assert data.get("asserts") and all(a.get("pass") for a in data["asserts"])
PY
    then rc=1; fi
  else
    rc=1
  fi
  assert_files+=(.assert-prov.json .assert-provisions-manifest.json)
fi

if [ -n "$JSON_OUT" ]; then
  python3 - "$OUT" "$JSON_OUT" "$rc" "${assert_files[@]}" <<'PYMERGE'
import json, pathlib, sys
out, dst, rc = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]), int(sys.argv[3])
asserts = []
for name in sys.argv[4:]:
    p = out / name
    if p.exists():
        asserts.extend(json.loads(p.read_text(encoding="utf-8"))["asserts"])
payload = {"schema": 1, "tool": "audio_gate", "asserts": asserts,
           "pass": rc == 0 and all(a.get("pass") for a in asserts)}
dst.parent.mkdir(parents=True, exist_ok=True)
dst.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
PYMERGE
fi
echo "[audio-gate] $([ "$rc" = 0 ] && echo PASS || echo FAIL)（kernel=$KERNEL，产物目录 $OUT）"
exit "$rc"
