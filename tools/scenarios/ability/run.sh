#!/usr/bin/env bash
# #237 能力验收三组场景（PC 壳，--start-preset + --state-out）。
# 用法：tools/scenarios/ability/run.sh <case>
#   case: highjump-ball | missile-fire | missile-drop
# 依赖：已建 `game-shell-pc`（cargo build -p game-shell-pc），无窗口环境。
set -u
cd "$(dirname "$0")/../../.."
BIN=${GAME_SHELL_BIN:-target/debug/game-shell-pc}
OUT=${OUT_DIR:-/tmp/ability-verify}
mkdir -p "$OUT"
case=${1:?用法: run.sh <highjump-ball|missile-fire|missile-drop>}

case "$case" in
highjump-ball)
  printf '800-830 A\n860-890 DOWN+A\n' > "$OUT/hj.script"
  "$BIN" --headless --start-preset high-jump-ball --script "$OUT/hj.script" \
      --frames 1000 --state-out "$OUT/hj.csv" > "$OUT/hj.log" 2>&1
  rc=$?
  # gear=$12（HIGHJUMP|MARUMARI）；末尾列序：...,missiles,max_missiles,health,health_hi,gear
  gear=$(awk -F, 'NR==801{print $NF}' "$OUT/hj.csv")
  echo "case=highjump-ball rc=$rc gear=$gear (期望 12)"
  [ "$rc" = 0 ] && [ "$gear" = "12" ]
  ;;
missile-fire|missile-drop)
  if [ "$case" = missile-fire ]; then printf '800-950 B\n' > "$OUT/mf.script";
  else printf '790-810 A\n830-870 B\n' > "$OUT/mf.script"; fi
  "$BIN" --headless --start-preset missile-start --script "$OUT/mf.script" \
      --frames 1100 --state-out "$OUT/$case.csv" > "$OUT/$case.log" 2>&1
  rc=$?
  if [ "$rc" = 101 ] && grep -q '对象槽号越界' "$OUT/$case.log"; then
    echo "case=$case BLOCKED：apply_missile_launch 传 0xD0 给 mem.object()（game-core 缺陷，待修复卡）"
    exit 3
  fi
  before=$(awk -F, 'NR==801{print $(NF-4)}' "$OUT/$case.csv")
  after=$(awk -F, 'NR==950{print $(NF-4)}' "$OUT/$case.csv")
  echo "case=$case rc=$rc missiles=${before}->${after} (期望递减)"
  [ "$rc" = 0 ] && [ "$((16#$before))" -gt "$((16#$after))" ]
  ;;
unarmed)
  # 反例（红判据）：不注入导弹/不选导弹模式，按 B 不能扣导弹（missiles 恒 00）。
  printf '9-18 START\n800-950 B\n' > "$OUT/unarmed.script"
  "$BIN" --headless --script "$OUT/unarmed.script" --frames 1000 --state-out "$OUT/unarmed.csv" > "$OUT/unarmed.log" 2>&1
  rc=$?
  before=$(awk -F, 'NR==801{print $(NF-4)}' "$OUT/unarmed.csv")
  after=$(awk -F, 'NR==950{print $(NF-4)}' "$OUT/unarmed.csv")
  echo "case=unarmed rc=$rc missiles=${before}->${after} (期望 00->00，未注入不能发生)"
  [ "$rc" = 0 ] && [ "$before" = "00" ] && [ "$after" = "00" ]
  ;;
*) echo "未知 case: $case"; exit 2;;
esac
