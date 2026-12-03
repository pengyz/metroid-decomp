local frames=460
local sched={}
local caps={}
sched[310]={start=true}
sched[311]={start=true}
sched[350]={start=true}
sched[351]={start=true}
caps[420]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots\\fceux-gen1\\case-fcprobe_f00420_game-in.png"
caps[460]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots\\fceux-gen1\\case-fcprobe_f00460_end.png"
local fx={}

for f=1,frames do
  for _,e in ipairs(fx) do if e.f==f then memory.writebyte(e.a,e.v) end end
  joypad.set(1, sched[f] or {})
  emu.frameadvance()
  if caps[f] then gui.savescreenshotas(caps[f]) end
end
-- 冲洗：截图后必须再推进几帧，否则 os.exit 丢图（团队实测 #340 thread seq3）
for i=1,3 do emu.frameadvance() end
os.exit(0)
