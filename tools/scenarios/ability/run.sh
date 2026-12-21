#!/usr/bin/env bash
# #237 能力验收三组场景（PC 壳，--start-preset + --state-out）。
# 用法：tools/scenarios/ability/run.sh <case>
#   case: highjump-ball | missile-fire | missile-drop
# 依赖：已建 `game-shell-pc`（cargo build -p game-oracle --bin game-shell-pc），无窗口环境。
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
missile-fire)
  printf '800-950 B\n' > "$OUT/mf.script"
  "$BIN" --headless --start-preset missile-start --script "$OUT/mf.script" \
      --frames 1100 --state-out "$OUT/mf.csv" > "$OUT/mf.log" 2>&1
  rc=$?
  before=$(awk -F, 'NR==801{print $(NF-4)}' "$OUT/mf.csv")
  after=$(awk -F, 'NR==900{print $(NF-4)}' "$OUT/mf.csv")
  echo "case=missile-fire rc=$rc missiles=${before}->${after} (期望递减：0A->...) "
  [ "$rc" = 0 ] && [ "$((16#$before))" -gt "$((16#$after))" ]
  ;;
missile-drop)
  # 导弹罐拾取：摆一个 pu_MISSILES 槽到 Samus 脚下（桥房 f790 屏位 06A/0B1），
  # 并把该图格的「实心块门」字节写成 $FF（UpdateAllPowerUps 的 room_byte>=A0 门）。
  # 拾取后 AddToMaxMissiles：$6879/$687A 各 +5（由 0A 变 0F）。
  printf '790-810 NONE\n' > "$OUT/md.script"
  "$BIN" --headless --start-preset missile-start --script "$OUT/md.script" \
      --frames 900 --state-out "$OUT/md.csv" \
      --poke 790:0x0748=9 --poke 790:0x0749=177 --poke 790:0x074A=106 \
      --poke 790:0x074B=0 --poke 790:0x62CD=255 > "$OUT/md.log" 2>&1
  rc=$?
  before=$(awk -F, 'NR==789{print $(NF-4)}' "$OUT/md.csv")
  after=$(awk -F, 'NR==791{print $(NF-4)}' "$OUT/md.csv")
  echo "case=missile-drop rc=$rc missiles=${before}->${after} (期望 0A->0F)"
  [ "$rc" = 0 ] && [ "$((16#$before))" -lt "$((16#$after))" ]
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
