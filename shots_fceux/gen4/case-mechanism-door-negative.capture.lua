local frames=600
local caps={}
local press={}
caps[470]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots_fceux\\gen4\\case-mechanism-door-negative_f00470_approach.png"
caps[481]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots_fceux\\gen4\\case-mechanism-door-negative_f00481_door-trigger.png"
caps[600]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots_fceux\\gen4\\case-mechanism-door-negative_f00600_end.png"
local fx={}
local wa={}
wa[#wa+1]={a=0x001d}
wa[#wa+1]={a=0x001e}
wa[#wa+1]={a=0x0074}
wa[#wa+1]={a=0x005a}
local ram_f=io.open("Z:\\home\\peng\\workspace\\metroid-decomp\\shots_fceux\\gen4\\case-mechanism-door-negative.ram.txt","w")

for f=1,frames do
  for _,e in ipairs(fx) do if e.f==f then memory.writebyte(e.a,e.v) end end
  local s=nil
  for _,p in ipairs(press) do if p.f==f then s=p.b end end
  joypad.set(1, s or {})
  emu.frameadvance()
  if ram_f then
    for _,w in ipairs(wa) do
      ram_f:write(string.format("%d %04X %d\n", f, w.a, memory.readbyte(w.a)))
    end
  end
  if caps[f] then
    gui.savescreenshotas(caps[f])
  end
end
-- 冲洗：截图后必须再推进几帧，否则 os.exit 丢图（团队实测 #340 thread seq3）
for i=1,3 do emu.frameadvance() end
if ram_f then ram_f:close() end
os.exit(0)
