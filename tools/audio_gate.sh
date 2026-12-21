#!/usr/bin/env bash
# 音频可听断言门禁（#258）：三条断言一键复跑，退出码 0=PASS / 1=断言失败 / 2=环境或输入错误。
# 用法：tools/audio_gate.sh            （默认产物落 analysis/verify/258-gate/）
#       OUT_DIR=/tmp/ag GAME_SHELL_BIN=target/debug/game-shell-pc tools/audio_gate.sh
set -u
cd "$(dirname "$0")/.."
JSON_OUT=""
if [ $# -gt 0 ]; then
  if [ "$1" = "--json-out" ] && [ $# -ge 2 ]; then
    JSON_OUT="$2"
  else
    echo "[audio-gate] 未知参数：$*（用法：tools/audio_gate.sh [--json-out FILE]）" >&2
    exit 2
  fi
fi
OUT=${OUT_DIR:-analysis/verify/258-gate}
BIN=${GAME_SHELL_BIN:-target/debug/game-shell-pc}
mkdir -p "$OUT"

if [ ! -x "$BIN" ]; then
  echo "[audio-gate] 找不到可执行文件：$BIN（先 cargo build -p game-oracle --bin game-shell-pc）" >&2
  exit 2
fi

# 1) 区域 BGM：从标题 START 进游戏，f520–700 应有持续音乐
cat > "$OUT/region.script" <<'EOF'
1-299 NONE
300-315 START
316-380 NONE
381-430 A
431-700 NONE
EOF
"$BIN" --headless --script "$OUT/region.script" --frames 700 \
  --audio-dump "$OUT/region.wav" > "$OUT/region.log" 2>&1 || true

# 2) 跳跃音效：静音区域（missile-start）里 f600 起跳，f600–620 应有非零音
printf '600-601 A\n602-700 NONE\n' > "$OUT/jump.script"
"$BIN" --headless --start-preset missile-start --script "$OUT/jump.script" \
  --frames 700 --audio-dump "$OUT/jump.wav" > "$OUT/jump.log" 2>&1 || true

# 3) 物品 BGM 回场：静音区域拾取导弹罐（poke 物品槽 + 实心块门），f820–1000 应仍有声
printf '790-810 NONE\n811-1000 NONE\n' > "$OUT/pick.script"
"$BIN" --headless --start-preset missile-start --script "$OUT/pick.script" \
  --frames 1000 --audio-dump "$OUT/item.wav" \
  --poke 790:0x0748=9 --poke 790:0x0749=177 --poke 790:0x074A=106 \
  --poke 790:0x074B=0 --poke 790:0x62CD=255 > "$OUT/item.log" 2>&1 || true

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
if [ -n "$JSON_OUT" ]; then
  python3 - "$OUT" "$JSON_OUT" "$rc" <<'PYMERGE'
import json, pathlib, sys
out, dst, rc = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]), int(sys.argv[3])
asserts = []
for name in (".assert-region.json", ".assert-jump.json", ".assert-item.json"):
    p = out / name
    if p.exists():
        asserts.extend(json.loads(p.read_text())["asserts"])
payload = {"schema": 1, "tool": "audio_gate", "asserts": asserts,
           "pass": rc == 0 and all(a.get("pass") for a in asserts)}
dst.parent.mkdir(parents=True, exist_ok=True)
dst.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
PYMERGE
fi
echo "[audio-gate] $([ "$rc" = 0 ] && echo PASS || echo FAIL)（产物目录 $OUT）"
exit "$rc"
