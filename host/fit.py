# Every hook in the real program, and the size function asked through ours.
import ctypes as C,time,os,sys
here=os.path.dirname(os.path.abspath(__file__)); vh=C.WinDLL(here+r'\ViceHook.dll'); vh.getGameBase.restype=C.c_size_t; b=vh.getGameBase()
at=dict(pick=0x7E93F0,size=0x7E9440,reset=0x26192A0,frame=0x24844D0,camera=0xF51CB0,eye=0x28F8850,edges=0x25F2A60,corners=0x67E110,haze=0xAA1290,overlay=0x1FB4190,flares=0x494EB0,screenshot=0x55DE988)
first=lambda:{n:C.string_at(b+a,1)[0] for n,a in at.items()}
was=first(); C.WinDLL(here+r'\Photo4K.asi'); time.sleep(5); now=first()
print(open(here+r'\Photo4K.log',encoding='utf8').read()); print('hooked',[n for n in at if now[n]==0xE9 and was[n]!=0xE9]); print('not',[n for n in at if now[n]!=0xE9])
if now['size']==0xE9:
    up=(C.c_float*64)(); up[36]=up[37]=2/3; w,h=C.c_int(),C.c_int()
    f=C.WINFUNCTYPE(C.c_int,C.c_void_p,C.c_void_p,C.c_void_p,C.c_int,C.c_int)(b+at['size']); f(C.addressof(up),C.addressof(w),C.addressof(h),1920,1080); print('size without a photo',w.value,h.value)
