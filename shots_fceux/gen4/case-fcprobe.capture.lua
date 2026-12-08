local frames=460
local caps={}
local press={}
press[#press+1]={f=310,b={start=true}}
press[#press+1]={f=311,b={start=true}}
press[#press+1]={f=350,b={start=true}}
press[#press+1]={f=351,b={start=true}}
caps[420]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots_fceux\\gen4\\case-fcprobe_f00420_game-in.png"
caps[460]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots_fceux\\gen4\\case-fcprobe_f00460_end.png"
local fx={}
local wa={}
wa[#wa+1]={a=0x002d}
wa[#wa+1]={a=0x001f}
wa[#wa+1]={a=0x001e}
wa[#wa+1]={a=0x001d}
wa[#wa+1]={a=0x001a}
wa[#wa+1]={a=0x002c}
local ram_f=io.open("Z:\\home\\peng\\workspace\\metroid-decomp\\shots_fceux\\gen4\\case-fcprobe.ram.txt","w")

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
