"""Exercise WM_NCACTIVATE only on an isolated NOVA --preview, on an invisible desktop.
No global keyboard, cursor, foreground changes or launch action. All samples stay private.
"""
from pathlib import Path
import os, time, sys, json, hashlib, subprocess
import win32api, win32gui as gui, win32con as con, win32service as svc
import win32process as proc, win32event, ctypes

def test(exe, out):
    out.mkdir(parents=True,exist_ok=False)
    pref = out/'NOVA'
    pref.mkdir()
    (pref/'rust-v7.json').write_text(json.dumps(dict(HdArt=False, Island=False, Top=False,
        Updates=False,AutoGames=False,GameMix=False,Sound={'Enabled':False,'Trigger':'','Target':''},
        Games=[],GameRules={},Pins=[],Shortcuts=[],MixPins=[],Sites={})),encoding='utf-8')
    poses = {'player':[8,8,296,296], 'mix':[8,312,296,144], 'auto':[312,312,296,144],
             'launch':[312,8,144,144], 'game':[464,8,144,144], 'system':[464,160,144,144],
             'profiles':[312,160,144,144]}
    layout = {'poses':{k:dict(zip('xywh',vals)) for k,vals in poses.items()},'apart':['mix','auto']}
    (pref/'desktop-v9.json').write_text(json.dumps(dict(lock=True,toolbar=False,layout=layout,narrow=layout)),encoding='utf-8')
    ctypes.windll.user32.SetProcessDPIAware()
    name='NOVA_PRIVATE_UI_TEST_'+str(os.getpid())
    desk=svc.CreateDesktop(name,0,con.GENERIC_ALL,None)
    desk.SetThreadDesktop()
    if int(ctypes.windll.user32.GetThreadDesktop(win32api.GetCurrentThreadId())) != int(desk):
        raise RuntimeError('Test desktop not selected')
    import win32ui
    info=proc.STARTUPINFO()
    info.lpDesktop = name
    env = dict(os.environ,LOCALAPPDATA=str(out),APPDATA=str(out),TEMP=str(out),TMP=str(out))
    p,t,pid,tid = proc.CreateProcess(str(exe),subprocess.list2cmdline([str(exe),'--preview']),None,None,False,con.CREATE_NO_WINDOW,env,str(out),info)
    print('QA PID',pid,'desktop',name,flush=True)
    hwnd=None
    def owned(w):
        return gui.IsWindow(w) and proc.GetWindowThreadProcessId(w)[1]==pid
    try:
        begin=time.monotonic()
        until=begin+14
        history=[]
        def watch(w):
            row=[hex(gui.GetWindowLong(w,con.GWL_STYLE)&0xffffffff),hex(gui.GetWindowLong(w,con.GWL_EXSTYLE)&0xffffffff),gui.IsWindowVisible(w)]
            if not history or row!=history[-1][1:]:
                history.append([round((time.monotonic()-begin)*1000),*row])
        while not hwnd and time.monotonic()<until:
            wins=[]
            def collect(w,_):
                if owned(w) and gui.GetWindowText(w).startswith('NOVA'):
                    watch(w)
                    if gui.IsWindowVisible(w): wins.append(w)
                return True
            gui.EnumWindows(collect,None)
            if wins:
                hwnd=wins[0]
                break
            if win32event.WaitForSingleObject(p,5)==con.WAIT_OBJECT_0:
                raise RuntimeError('Preview exited: '+str(proc.GetExitCodeProcess(p)))
        if not hwnd: raise RuntimeError('Preview not found')
        until=time.monotonic()+2
        while time.monotonic()<until:
            watch(hwnd)
            time.sleep(.015)
        print('style history [ms, style, exstyle, visible]',history[:12])
        win=gui.GetWindowRect(hwnd)
        width=min(609,win[2]-win[0])
        height=min(72,win[3]-win[1])
        style=gui.GetWindowLong(hwnd,con.GWL_STYLE)&0xffffffff
        ex=gui.GetWindowLong(hwnd,con.GWL_EXSTYLE)&0xffffffff
        print('viewport',win,hex(style),hex(ex),'caption',bool(style&con.WS_CAPTION),'edge',bool(ex&con.WS_EX_WINDOWEDGE),flush=True)
        dc=gui.GetWindowDC(hwnd)
        src=win32ui.CreateDCFromHandle(dc)
        mem=src.CreateCompatibleDC()
        bitmap=win32ui.CreateBitmap()
        bitmap.CreateCompatibleBitmap(src,width,height)
        old=mem.SelectObject(bitmap)
        frames=[]
        no_redirection=bool(ex & 0x200000)
        def sample(i, start):
            now=time.perf_counter()
            st=gui.GetWindowLong(hwnd,con.GWL_STYLE)&0xffffffff
            exst=gui.GetWindowLong(hwnd,con.GWL_EXSTYLE)&0xffffffff
            # DirectComposition bypasses GetWindowDC. Do not treat unreadable
            # pixels as visual evidence. Verify styles after each transition.
            if not no_redirection:
                mem.BitBlt((0,0),(width,height),src,(0,0),con.SRCCOPY)
            frames.append((i,round((now-start)*1000,2),None if no_redirection else bitmap.GetBitmapBits(True),st,exst))
        try:
            sample(-1,time.perf_counter())
            for i in range(12):
                if not owned(hwnd): raise RuntimeError('Test HWND lost')
                gui.SendMessageTimeout(hwnd,con.WM_NCACTIVATE,1-i%2,0,con.SMTO_ABORTIFHUNG,1800)
                start=time.perf_counter()
                for ms in (0,1,3,8,16,24,36,54,93):
                    delay=ms/1000-(time.perf_counter()-start)
                    if delay>0: time.sleep(delay)
                    sample(i,start)
        finally:
            mem.SelectObject(old)
            gui.DeleteObject(bitmap.GetHandle())
            mem.DeleteDC()
            gui.ReleaseDC(hwnd,dc)
    finally:
        if hwnd and owned(hwnd): gui.PostMessage(hwnd,con.WM_CLOSE,0,0)
        if win32event.WaitForSingleObject(p,3500)!=con.WAIT_OBJECT_0: proc.TerminateProcess(p,1)
        p.Close(); t.Close()
    from PIL import Image
    report=dict(exe=hashlib.sha256(exe.read_bytes()).hexdigest(),style=hex(style),exstyle=hex(ex),rect=win,history=history,frames=[])
    report['capture']='style-only' if no_redirection else 'GDI + style'
    for j,(activation,ms,data,st,exst) in enumerate(frames):
        state=dict(frame=j,activation=activation,elapsed_ms=ms,caption=bool(st&con.WS_CAPTION),edge=bool(exst&con.WS_EX_WINDOWEDGE))
        report['frames'].append(state)
        if data is None: continue
        # Visible BGR values only. The fourth byte of a compatible DC is unused.
        # A non-input Win32 desktop can expose stale pixels underneath the NC
        # strip. Keep only the measurements and hashes, never the pictures.
        im=Image.frombytes("RGB",(width,height),data,'raw','BGRX',0,1)
        px=im.load()
        white=[sum(1 for x in range(width) if min(px[x,y])>=224) for y in range(height)]
        if j==0: initial=white
        diff=[x-y for x,y in zip(white,initial)]
        state.update(white=max(white),row=white.index(max(white)),white_added=max(diff),new_strip=max(diff)>width*.6,sha256=hashlib.sha256(im.tobytes()).hexdigest())
    report['frame_style_count']=sum(x['caption'] or x['edge'] for x in report['frames'])
    print('Samples with caption or edge:',report['frame_style_count'],'/',len(frames))
    if no_redirection:
        print('No GDI pixels available on DirectComposition. Only checked styles.')
        (out/'frames.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
        return int(report['frame_style_count']>0)
    report['changes_with_strip']=len(set(x['activation'] for x in report['frames'] if x['new_strip']))
    print('Transitions with a new white line wider than 60% of the window:',report['changes_with_strip'],'/ 12')
    (out/'frames.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
    print('frames',len(frames),'distinct',len(set(x['sha256'] for x in report['frames'])),'initial white',report['frames'][0]['white'],'largest count',max(report['frames'],key=lambda x:x['white']))
if __name__=='__main__':sys.exit(test(Path(sys.argv[1]).resolve(strict=True),Path(sys.argv[2]).resolve()))
