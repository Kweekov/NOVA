"""Start the installed NOVA in the desktop shell's normal user context."""
import os
import sys
from pathlib import Path
import win32com.client

shell = win32com.client.Dispatch("Shell.Application")
desktop = shell.Windows().FindWindowSW(0, 0, 8, 0, 1)
exe = Path(os.environ["LOCALAPPDATA"]) / "Programs" / "NOVA" / "NOVA.exe"
if not exe.is_file():
    raise FileNotFoundError(exe)
if sys.argv[1:] == ["--startup"]:
    folder = Path(win32com.client.Dispatch("WScript.Shell").SpecialFolders("Startup"))
    shortcut = folder / "NOVA (автозапуск).lnk"
    link = win32com.client.Dispatch("WScript.Shell").CreateShortcut(str(shortcut))
    if not shortcut.is_file() or Path(link.TargetPath) != exe or link.Arguments != "--startup":
        raise RuntimeError("Unexpected startup shortcut")
    target = shortcut
elif len(sys.argv) == 1:
    target = exe
else:
    raise ValueError("Expected no arguments or --startup")
desktop.Document.Application.ShellExecute(str(target), "", str(exe.parent), "open", 1)
