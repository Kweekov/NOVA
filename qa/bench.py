"""NOVA private desktop A/B. No input, switches, audio actions or user profile.
Run with py -3 work/ab91/bench.py old.exe first.exe [--opengl].
Paths are relative to this script. Results in the timestamped run directory.
"""
import os
import time
import hashlib
import argparse
import json
import statistics
import subprocess
import ctypes
import shutil
from pathlib import Path
import win32api
import win32gui as gui
import win32con as con
import win32service as svc
import win32process as proc
import win32event
import win32pdh as pdh

BASE = Path(__file__).resolve().parent
POSES = {'player':[8,8,296,296], 'mix':[8,312,296,144], 'auto':[312,312,296,144],
         'launch':[312,8,144,144], 'game':[464,8,144,144], 'system':[464,160,144,144],
         'profiles':[312,160,144,144]}
LAYOUT = {'poses':{k:dict(zip('xywh',vals)) for k,vals in POSES.items()},'apart':['mix','auto']}
TIMES = ('UserTime','KernelTime')
TRAY = 'NOVA.7.NotificationArea'

def prep(out, exe, screen):
    pref = out/'NOVA'
    pref.mkdir(parents=True)
    cfg = dict(HdArt=False, Island=False, Top=False, Updates=False, AutoGames=False,Screen=screen,
               GameMix=False, Sound={'Enabled':False,'Trigger':'','Target':''},
               Pins=[], MixPins=[], Sites={}, Shortcuts=[], Games=[])
    (pref/'rust-v7.json').write_text(json.dumps(cfg),encoding='utf-8')
    (pref/'desktop-v9.json').write_text(json.dumps(dict(lock=True,toolbar=False,layout=LAYOUT,narrow=LAYOUT)),encoding='utf-8')
    # Give PDH an unambiguous instance name even if another benchmark runs.
    binary = out/f'NvAB{os.getpid()}.exe'
    shutil.copyfile(exe,binary)
    assert hashlib.sha256(exe.read_bytes()).digest()==hashlib.sha256(binary.read_bytes()).digest()
    return binary

def run(exe,mode,out,opengl,screen):
    out = out/(exe.stem+'-'+mode)
    binary = prep(out,exe,screen)
    if gui.FindWindow(TRAY,None) or gui.FindWindow('Shell_TrayWnd',None):
        raise RuntimeError('Test desktop not isolated, abort')
    args = [str(binary),'--'+mode] + (['--opengl'] if opengl else [])
    info=proc.STARTUPINFO()
    info.lpDesktop = desktop_name
    env = dict(os.environ,LOCALAPPDATA=str(out),APPDATA=str(out),TEMP=str(out),TMP=str(out))
    p,t,pid,tid = proc.CreateProcess(str(binary),subprocess.list2cmdline(args),None,None,False,con.CREATE_NO_WINDOW,env,str(out),info)
    print(exe.name,mode,pid,'warming up...',flush=True)
    q = None
    rows = []
    def alive():
        if win32event.WaitForSingleObject(p,0)==con.WAIT_OBJECT_0:
            raise RuntimeError(f'Exited unexpectedly: {proc.GetExitCodeProcess(p)}')
    def find():
        wins=[]
        def collect(w,_):
            if proc.GetWindowThreadProcessId(w)[1]==pid:
                cls=gui.GetClassName(w)
                if (mode=='preview' and gui.IsWindowVisible(w) and gui.GetWindowText(w).startswith('NOVA')) or (mode=='startup' and cls==TRAY):
                    wins.append(w)
            return True
        gui.EnumWindows(collect,None)
        return wins[0] if wins else None
    try:
        deadline = time.monotonic()+14
        while not find():
            alive()
            if time.monotonic()>deadline: raise RuntimeError('Private window missing')
            time.sleep(.1)
        time.sleep(7)
        alive()
        hwnd = find()
        if not hwnd: raise RuntimeError('Preview/tray window missing')
        rect=gui.GetWindowRect(hwnd)
        print('window',rect,flush=True)
        q=pdh.OpenQuery()
        counters=[pdh.AddEnglishCounter(q,fr'\Process({binary.stem})\{name}') for name in ('ID Process','Working Set - Private','Private Bytes')]
        start=time.perf_counter()
        for i in range(31):
            delay=start+i-time.perf_counter()
            if delay>0: time.sleep(delay)
            alive()
            pdh.CollectQueryData(q)
            check,ws,priv=[pdh.GetFormattedCounterValue(h,pdh.PDH_FMT_LARGE)[1] for h in counters]
            if check!=pid or min(ws,priv)<=0: raise RuntimeError('PDH instance mismatch')
            times=proc.GetProcessTimes(p)
            rows.append(dict(sec=time.perf_counter()-start,ws_private=ws,private_bytes=priv,
                             cpu_s=sum(times[k] for k in TIMES)/1e7))
        if not find(): raise RuntimeError('Window disappeared')
    finally:
        if q is not None: pdh.CloseQuery(q)
        # Stop only the process created here, via the original process handle.
        if win32event.WaitForSingleObject(p,0)!=con.WAIT_OBJECT_0: proc.TerminateProcess(p,0)
        win32event.WaitForSingleObject(p,3500)
        p.Close()
        t.Close()
        binary.unlink(missing_ok=True)
    stats=dict(exe=exe.name,sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),mode=mode,args=args[1:],
               n=len(rows),warmup_s=7,rect=rect,screen=screen)
    for k in ('ws_private','private_bytes'):
        values=[r[k]/2**20 for r in rows]
        stats[k+'_MiB']=[round(f(values),4) for f in (min,statistics.median,max)]
    stats['cpu_s']=rows[-1]['cpu_s']-rows[0]['cpu_s']
    stats['elapsed_s']=rows[-1]['sec']-rows[0]['sec']
    stats['logical_cores']=os.cpu_count()
    stats['cpu_pct']=round(100*stats['cpu_s']/stats['elapsed_s']/stats['logical_cores'],4)
    print(json.dumps(stats),flush=True)
    (out/'results.json').write_text(json.dumps(dict(summary=stats,rows=rows),indent=2),encoding='utf-8')

if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('binaries',nargs='+')
    parser.add_argument('--mode',choices=['preview','startup','both'],default='both')
    parser.add_argument('--opengl',action='store_true')
    parser.add_argument('--screen',type=int,choices=[0,1],default=0,help='NOVA screen index (0 is primary)')
    args=parser.parse_args()
    ctypes.windll.user32.SetProcessDPIAware()
    desktop_name='NOVA_PRIVATE_AB_'+str(os.getpid())
    desk=svc.CreateDesktop(desktop_name,0,con.GENERIC_ALL,None)
    desk.SetThreadDesktop()
    if int(ctypes.windll.user32.GetThreadDesktop(win32api.GetCurrentThreadId()))!=int(desk):
        raise RuntimeError('Failed to select private desktop')
    base=BASE/(time.strftime('%Y%m%d-%H%M%S')+'-'+str(os.getpid()))
    base.mkdir()
    print(base.name,flush=True)
    for mode in (('preview','startup') if args.mode=='both' else (args.mode,)):
        for name in args.binaries:
            exe=(BASE/name).resolve(strict=True)
            if exe.parent!=BASE or exe.suffix.lower()!='.exe': raise ValueError('Use a local benchmark copy')
            run(exe,mode,base,args.opengl,args.screen)
