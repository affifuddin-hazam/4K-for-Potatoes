# "late.py": the plugin is there before ViceHook. "late.py none": ViceHook never comes.
import ctypes as C,time,os,sys
here=os.path.dirname(os.path.abspath(__file__)); p=C.WinDLL(here+r'\Photo4K.asi'); time.sleep(3)
if 'none' not in sys.argv: vh=C.WinDLL(here+r'\ViceHook.dll'); vh.getGameBase.restype=C.c_size_t; vh.getGameBase()
time.sleep(10); print(open(here+r'\Photo4K.log',encoding='utf8').read())
