local frames=600
local sched={}
local caps={}
caps[470]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots\\fceux-gen1\\case-mechanism-door-negative_f00470_approach.png"
caps[481]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots\\fceux-gen1\\case-mechanism-door-negative_f00481_door-trigger.png"
caps[600]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots\\fceux-gen1\\case-mechanism-door-negative_f00600_end.png"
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
