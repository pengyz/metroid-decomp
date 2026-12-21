#!/usr/bin/env bash
# 三区 BGM 出声门禁（#260）：Brinstar / Norfair / Kraid 各进区一次并拾取一件物品，
# 用物品音乐结束后的 `start_music` 回归链验证「进区后 BGM 起播」。
#
# 为什么走物品回归链：本树普通载房（固定房间启动）不会重发区域音乐请求，只有
# 物品音结束（D92C→start_music）或电梯会按 InArea 重读 AreaMusicFlag；所以三区
# 必须走同一条可达链才有可比性（见 docs/findings/audio-gate.md §0）。
#
# 退出码：0=三区全过；1=至少一区 FAIL（打印区名与窗口）；2=输入错误。
# 说明：本脚本仍走 legacy game-oracle 宿主的 --start-* 参数，仅作 legacy 三区回归；
#       modern 音频路径与 provisions/manifest 探针见 tools/audio_gate.sh --kernel modern。
set -u
BIN=${1:-./target/debug/game-shell-pc}
OUT=${2:-analysis/verify/260}
mkdir -p "$OUT"
A="$OUT/assert.py"
cat > "$A" <<'PY'
import sys
sys.path.insert(0, "tools")
PY
fail=0
run_area() { # name start_args window label_thresholds
  local name=$1 start=$2 win=$3 th=$4
  local wav="$OUT/${name}.wav"
  # shellcheck disable=SC2086
  "$BIN" --headless $start --start-frame 60 \
    --poke 470:0x0748=9 --poke 470:0x0749=177 --poke 470:0x074A=145 \
    --poke 470:0x074B=0 --poke 470:0x62CD=255 \
    --script "$OUT/none.script" --frames "${FRAMES:-900}" \
    --state-out "$OUT/${name}.csv" --audio-dump "$wav" > "$OUT/${name}.log" 2>&1
  local rc=$?
  if [ $rc -ne 0 ]; then echo "  input-error rc=$rc" >> "$OUT/${name}.assert"; fi
  python3 tools/audio_assert.py --wav "$wav" --assert "${name}@${win}:${th}" \
    >> "$OUT/${name}.assert" 2>&1
  local arc=$?
  local line
  line=$(grep -E '^\[audio-assert\]' "$OUT/${name}.assert" | tail -1)
  if [ $arc -eq 0 ]; then
    echo "PASS  $name  $line"
  else
    echo "FAIL  $name  $line  (命令rc=$rc)"
    fail=1
  fi
}
printf '1-200 NONE\n' > "$OUT/none.script"
run_area brinstar "--start-preset missile-start --start-area 0" "800-900" "rms>=800:nonzero>=0.5"
run_area norfair  "--start-room 0x00 --start-area 1 --start-map 19,14" "800-900" "rms>=400:nonzero>=0.5"
run_area kraid    "--start-room 0x06 --start-area 2 --start-map 0x1D,0x06" "800-900" "rms>=300:nonzero>=0.5"
exit $fail
