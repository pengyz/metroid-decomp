local frames=600
local caps={}
local press={}
press[#press+1]={f=22,b={start=true}}
press[#press+1]={f=23,b={start=true}}
press[#press+1]={f=26,b={start=true}}
press[#press+1]={f=27,b={start=true}}
press[#press+1]={f=500,b={down=true}}
press[#press+1]={f=501,b={down=true}}
press[#press+1]={f=502,b={down=true}}
press[#press+1]={f=503,b={down=true}}
press[#press+1]={f=504,b={down=true}}
press[#press+1]={f=505,b={down=true}}
press[#press+1]={f=506,b={down=true}}
press[#press+1]={f=512,b={right=true}}
press[#press+1]={f=513,b={right=true}}
press[#press+1]={f=514,b={right=true}}
press[#press+1]={f=515,b={right=true}}
press[#press+1]={f=516,b={right=true}}
press[#press+1]={f=517,b={right=true}}
press[#press+1]={f=518,b={right=true}}
press[#press+1]={f=519,b={right=true}}
press[#press+1]={f=520,b={right=true}}
press[#press+1]={f=521,b={right=true}}
press[#press+1]={f=522,b={right=true}}
press[#press+1]={f=523,b={right=true}}
press[#press+1]={f=524,b={right=true}}
press[#press+1]={f=525,b={right=true}}
press[#press+1]={f=526,b={right=true}}
press[#press+1]={f=527,b={right=true}}
press[#press+1]={f=528,b={right=true}}
press[#press+1]={f=529,b={right=true}}
press[#press+1]={f=530,b={right=true}}
press[#press+1]={f=531,b={right=true}}
press[#press+1]={f=532,b={right=true}}
press[#press+1]={f=533,b={right=true}}
press[#press+1]={f=534,b={right=true}}
press[#press+1]={f=535,b={right=true}}
press[#press+1]={f=536,b={right=true}}
press[#press+1]={f=537,b={right=true}}
press[#press+1]={f=538,b={right=true}}
press[#press+1]={f=539,b={right=true}}
press[#press+1]={f=540,b={right=true}}
press[#press+1]={f=541,b={right=true}}
press[#press+1]={f=542,b={right=true}}
press[#press+1]={f=543,b={right=true}}
press[#press+1]={f=544,b={right=true}}
press[#press+1]={f=545,b={right=true}}
press[#press+1]={f=546,b={right=true}}
press[#press+1]={f=547,b={right=true}}
press[#press+1]={f=548,b={right=true}}
press[#press+1]={f=549,b={right=true}}
press[#press+1]={f=550,b={right=true}}
press[#press+1]={f=551,b={right=true}}
press[#press+1]={f=552,b={right=true}}
press[#press+1]={f=553,b={right=true}}
press[#press+1]={f=554,b={right=true}}
press[#press+1]={f=555,b={right=true}}
press[#press+1]={f=556,b={right=true}}
press[#press+1]={f=562,b={up=true}}
press[#press+1]={f=563,b={up=true}}
press[#press+1]={f=564,b={up=true}}
press[#press+1]={f=565,b={up=true}}
press[#press+1]={f=566,b={up=true}}
press[#press+1]={f=567,b={up=true}}
press[#press+1]={f=568,b={up=true}}
caps[476]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots_fceux\\gen4\\case-morphball-tail-probe_f00476_pre.png"
caps[576]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots_fceux\\gen4\\case-morphball-tail-probe_f00576_tail576.png"
caps[588]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots_fceux\\gen4\\case-morphball-tail-probe_f00588_tail588.png"
caps[600]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots_fceux\\gen4\\case-morphball-tail-probe_f00600_end.png"
local fx={}
local wa={}
wa[#wa+1]={a=0x0014}
local ram_f=io.open("Z:\\home\\peng\\workspace\\metroid-decomp\\shots_fceux\\gen4\\case-morphball-tail-probe.ram.txt","w")
fx[#fx+1]={f=470,a=0x6878,v=16}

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
