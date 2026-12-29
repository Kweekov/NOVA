"""Private desktop NOVA tray lifecycle QA. Sends only process-local window messages."""
import os, time, sys, json, hashlib, subprocess, ctypes, shutil
import win32api, win32gui as gui, win32con as con, win32service as svc
import win32process as proc, win32event
import win32pdh as pdh
from statistics import median
from pathlib import Path
TRAY='NOVA.7.NotificationArea'
KEY=0x312
NAME='NOVA_PRIVATE_TRAY_QA_'+str(os.getpid())
def main(exe,out,legacy_gl=False):
    pref=out/'NOVA'
    pref.mkdir(parents=True,exist_ok=False)
    poses = {'player':[8,8,296,296], 'mix':[8,312,296,144], 'auto':[312,312,296,144],
             'launch':[312,8,144,144], 'game':[464,8,144,144], 'system':[464,160,144,144],
             'profiles':[312,160,144,144]}
    layout={'poses':{k:dict(zip('xywh',vals)) for k,vals in poses.items()},'apart':['mix','auto']}
    cfg=dict(HdArt=False,Island=False,Top=False,Updates=False,AutoGames=False,GameMix=False,HideInGames=False,
             Sound={'Enabled':False,'Trigger':'','Target':''},GameRules={},Pins=[],MixPins=[],Sites={},Shortcuts=[],Games=[])
    (pref/'rust-v7.json').write_text(json.dumps(cfg),encoding='utf-8')
    (pref/'desktop-v9.json').write_text(json.dumps(dict(lock=True,toolbar=False,layout=layout,narrow=layout)),encoding='utf-8')
    binary=out/f'NvTrayTest{os.getpid()}.exe'
    shutil.copyfile(exe,binary)
    ctypes.windll.user32.SetProcessDPIAware()
    desk=svc.CreateDesktop(NAME,0,con.GENERIC_ALL,None)
    desk.SetThreadDesktop()
    if int(ctypes.windll.user32.GetThreadDesktop(win32api.GetCurrentThreadId())) != int(desk):
        raise RuntimeError('Test desktop not selected')
    if gui.FindWindow(TRAY,None) or gui.FindWindow('Shell_TrayWnd',None):
        raise RuntimeError('Desktop not isolated')
    info=proc.STARTUPINFO()
    info.lpDesktop=NAME
    env=dict(os.environ,LOCALAPPDATA=str(out),APPDATA=str(out),TEMP=str(out),TMP=str(out))
    p,t,pid,tid = proc.CreateProcess(str(binary),subprocess.list2cmdline([str(binary),'--startup']),None,None,False,con.CREATE_NO_WINDOW,env,str(out),info)
    print('QA PID',pid,'desktop',NAME,flush=True)
    records=[]
    samples=[]
    summary={}
    q=None
    started=time.perf_counter()
    def alive():
        if win32event.WaitForSingleObject(p,0)==con.WAIT_OBJECT_0:
            raise RuntimeError('Test process exited: '+str(proc.GetExitCodeProcess(p)))
    def measure(phase,start):
        alive()
        pdh.CollectQueryData(q)
        check,ws,priv=[pdh.GetFormattedCounterValue(h,pdh.PDH_FMT_LARGE)[1] for h in counters]
        if check!=pid or min(ws,priv)<=0:
            raise RuntimeError('PDH instance mismatch')
        samples.append(dict(phase=phase,sec=round(time.perf_counter()-started,3),
                            phase_s=round(time.perf_counter()-start,3),working_set_private=ws,private_bytes=priv))
    def series(phase,duration,visible):
        """Half-second samples of the same running process, endpoints included."""
        begin=time.perf_counter()
        for i in range(2*duration+1):
            time.sleep(max(0,begin+i*.5-time.perf_counter()))
            measure(phase,begin)
            s=state()
            main=s.get('main',{})
            if ('tray' not in s or main.get('visible',False)!=visible or s.get('island',{}).get('visible',False)):
                raise RuntimeError(f'Unexpected windows in {phase}: {s}')
            samples[-1]['main_hwnd_exists']=bool(main)
            samples[-1]['main_rect']=main.get('rect')
        rows=[r for r in samples if r['phase']==phase]
        desc=dict(n=len(rows),duration_s=rows[-1]['phase_s'])
        for key in ('working_set_private','private_bytes'):
            vals=[r[key]/2**20 for r in rows]
            desc[key+'_MiB']={k:round(v,3) for k,v in (
                ('minimum',min(vals)),('median',median(vals)),('maximum',max(vals)),
                ('last',vals[-1]),('last_2s_median',median(vals[-5:])) )}
        summary[phase]=desc
        print(phase,'MiB',desc['working_set_private_MiB'],flush=True)
    def owned(w):return gui.IsWindow(w) and proc.GetWindowThreadProcessId(w)[1]==pid
    def state():
        alive()
        values={}
        def one(w,_):
            if owned(w):
                cls=gui.GetClassName(w)
                title=gui.GetWindowText(w)
                category='tray' if cls==TRAY else 'main' if title=='NOVA' else 'island' if 'Островок' in title else None
                if category:
                    x,y,r,b=gui.GetWindowRect(w)
                    style=gui.GetWindowLong(w,con.GWL_STYLE)&0xffffffff
                    ex=gui.GetWindowLong(w,con.GWL_EXSTYLE)&0xffffffff
                    visible=gui.IsWindowVisible(w) and x>-8000 and y>-8000 and r-x>8 and b-y>8
                    values[category]=dict(hwnd=w,rect=[x,y,r-x,b-y],visible=bool(visible),dcomp=bool(ex&0x200000),
                        style=hex(style),exstyle=hex(ex),caption=bool(style&con.WS_CAPTION))
            return True
        gui.EnumWindows(one,None)
        return values
    def modules():
        keys=['d3d11.dll','dcomp.dll','dxgi.dll','opengl32.dll','nvoglv64.dll','d2d1.dll']
        libs=set(Path(proc.GetModuleFileNameEx(p,m)).name.lower() for m in proc.EnumProcessModules(p))
        return sorted(libs.intersection(keys))
    def post(category,msg,wp,lp=0):
        w=state()[category]['hwnd']
        if not owned(w): raise RuntimeError('Test window no longer belongs to QA PID')
        gui.PostMessage(w,msg,wp,lp)
    def step(tag,main,island,full=None,delay=.55):
        time.sleep(delay)
        until=time.perf_counter()+4
        while True:
            s=state()
            m=s.get('main',{})
            i=s.get('island',{})
            ok='tray' in s and m.get('visible',False)==main and i.get('visible',False)==island
            if ok and full is not None:ok=(m['rect'][2]>900)==full
            if ok or time.perf_counter()>until:break
            time.sleep(.10)
        libs=modules()
        if (main or island) and legacy_gl:
            ok=ok and 'nvoglv64.dll' in libs and 'opengl32.dll' in libs
            ok=ok and all(not v['dcomp'] for k,v in s.items() if v['visible'])
        elif main or island:
            ok=ok and 'd3d11.dll' in libs and 'dcomp.dll' in libs and 'nvoglv64.dll' not in libs
            ok=ok and all(not v['caption'] and v['dcomp'] for k,v in s.items() if v['visible'])
        rec=dict(tag=tag,ok=ok,sec=round(time.perf_counter()-started,2),windows=s,modules=libs)
        records.append(rec)
        print(tag,ok,m.get('rect'),i.get('rect'),libs,flush=True)
        if not ok: print(s,flush=True)
        return ok
    try:
        if not step('tray-only',False,False,delay=1.5):return 2
        q=pdh.OpenQuery()
        counters=[pdh.AddEnglishCounter(q,fr'\Process({binary.stem})\{name}') for name in ('ID Process','Working Set - Private','Private Bytes')]
        series('cold_tray',1,False)
        post('tray',0x8002,0)
        if not step('tray-show',True,False):return 2
        if not legacy_gl:
            time.sleep(0.7)
            for f in ('rust-v7.json','desktop-v9.json'):
                assert json.loads((pref/(f+'.bak')).read_text('utf-8'))
            def right_menu():
                pos=80+100*65536
                handle=state()['main']['hwnd']
                assert owned(handle)
                for msg,w,l in [(con.WM_NCACTIVATE,1,0),(con.WM_SETFOCUS,0,0),(con.WM_MOUSEMOVE,0,pos-1),(con.WM_MOUSEMOVE,0,pos),(con.WM_RBUTTONDOWN,con.MK_RBUTTON,pos),(con.WM_RBUTTONUP,0,pos)]:
                    gui.PostMessage(handle,msg,w,l)
                assert step('right-open',True,False,True)
            right_menu()
            post('main',con.WM_KILLFOCUS,0)
            assert step('blur-closes-menu',True,False,False)
            right_menu()
            pos=418+143*65536
            handle=state()['main']['hwnd']
            assert owned(handle)
            for msg,w in [(con.WM_MOUSEMOVE,0),(con.WM_LBUTTONDOWN,con.MK_LBUTTON),(con.WM_LBUTTONUP,0)]:
                gui.PostMessage(handle,msg,w,pos)
            assert step('outside-closes-menu',True,False,False)
            right_menu()
        post('tray',KEY,1)
        if not step('hide',False,False):return 2
        post('tray',KEY,2)
        if not step('island-only',False,True):return 2
        post('tray',KEY,1)
        if not step('show-with-island',True,True):return 2
        post('tray',KEY,2)
        if not step('island-off',True,False,False):return 2
        def toggle_toolbar():
            post('main',con.WM_KEYDOWN,ord('T'),0x00140001)
            post('main',con.WM_KEYUP,ord('T'),0xc0140001)
        toggle_toolbar()
        step('toolbar-on',True,False,True)
        toggle_toolbar()
        step('toolbar-off',True,False,False)
        post('main',con.WM_CLOSE,0)
        if not step('close-to-tray',False,False):return 2
        post('tray',0x8002,0)
        if not step('show-again',True,False,False):return 2
        series('before_hide',2,True)
        post('tray',KEY,1)
        if not step('hide-for-8s',False,False,delay=.10):return 2
        series('hot_tray',8,False)
        post('tray',0x8002,0)
        if not step('show-after-8s',True,False,False):return 2
        series('after_wake',2,True)
        return 0 if all(r['ok'] for r in records) else 1
    finally:
        if q is not None:pdh.CloseQuery(q)
        if win32event.WaitForSingleObject(p,0)!=con.WAIT_OBJECT_0:proc.TerminateProcess(p,0)
        win32event.WaitForSingleObject(p,3500)
        p.Close();t.Close()
        report=dict(sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),legacy_gl=legacy_gl,steps=records,memory=summary,samples=samples)
        (out/'lifecycle.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
        binary.unlink()
if __name__=='__main__':sys.exit(main(Path(sys.argv[1]).resolve(strict=True),Path(sys.argv[2]).resolve(),'--legacy' in sys.argv[3:]))
