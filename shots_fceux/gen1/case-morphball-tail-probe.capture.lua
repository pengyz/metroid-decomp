local frames=600
local sched={}
local caps={}
sched[22]={start=true}
sched[23]={start=true}
sched[26]={start=true}
sched[27]={start=true}
sched[500]={down=true}
sched[501]={down=true}
sched[502]={down=true}
sched[503]={down=true}
sched[504]={down=true}
sched[505]={down=true}
sched[506]={down=true}
sched[512]={right=true}
sched[513]={right=true}
sched[514]={right=true}
sched[515]={right=true}
sched[516]={right=true}
sched[517]={right=true}
sched[518]={right=true}
sched[519]={right=true}
sched[520]={right=true}
sched[521]={right=true}
sched[522]={right=true}
sched[523]={right=true}
sched[524]={right=true}
sched[525]={right=true}
sched[526]={right=true}
sched[527]={right=true}
sched[528]={right=true}
sched[529]={right=true}
sched[530]={right=true}
sched[531]={right=true}
sched[532]={right=true}
sched[533]={right=true}
sched[534]={right=true}
sched[535]={right=true}
sched[536]={right=true}
sched[537]={right=true}
sched[538]={right=true}
sched[539]={right=true}
sched[540]={right=true}
sched[541]={right=true}
sched[542]={right=true}
sched[543]={right=true}
sched[544]={right=true}
sched[545]={right=true}
sched[546]={right=true}
sched[547]={right=true}
sched[548]={right=true}
sched[549]={right=true}
sched[550]={right=true}
sched[551]={right=true}
sched[552]={right=true}
sched[553]={right=true}
sched[554]={right=true}
sched[555]={right=true}
sched[556]={right=true}
sched[562]={up=true}
sched[563]={up=true}
sched[564]={up=true}
sched[565]={up=true}
sched[566]={up=true}
sched[567]={up=true}
sched[568]={up=true}
caps[476]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots\\fceux-gen1\\case-morphball-tail-probe_f00476_pre.png"
caps[576]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots\\fceux-gen1\\case-morphball-tail-probe_f00576_tail576.png"
caps[588]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots\\fceux-gen1\\case-morphball-tail-probe_f00588_tail588.png"
caps[600]="Z:\\home\\peng\\workspace\\metroid-decomp\\shots\\fceux-gen1\\case-morphball-tail-probe_f00600_end.png"
local fx={}
fx[#fx+1]={f=470,a=0x6878,v=10}

for f=1,frames do
  for _,e in ipairs(fx) do if e.f==f then memory.writebyte(e.a,e.v) end end
  joypad.set(1, sched[f] or {})
  emu.frameadvance()
  if caps[f] then gui.savescreenshotas(caps[f]) end
end
-- 冲洗：截图后必须再推进几帧，否则 os.exit 丢图（团队实测 #340 thread seq3）
for i=1,3 do emu.frameadvance() end
os.exit(0)
