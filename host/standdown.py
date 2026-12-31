# With a launcher's library in memory (mapped, not run; PHOTO4K_LAUNCHER: its full path): the plugin leaves it to it, unless its own 4K photos are off.
import ctypes as C,time,os
here=os.path.dirname(os.path.abspath(__file__)); k=C.WinDLL('kernel32'); k.LoadLibraryExW.restype=C.c_void_p
print('launcher mapped',bool(k.LoadLibraryExW(os.environ['PHOTO4K_LAUNCHER'],None,1)))
C.WinDLL(here+r'\ViceHook.dll'); C.WinDLL(here+r'\Photo4K.asi'); time.sleep(6); print(open(here+r'\Photo4K.log',encoding='utf8').read())
