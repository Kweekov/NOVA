"""Orbit • own-window example for Windows. Only the UI thread calls Tk."""
import json
import math
import queue
import sys
import threading
import tkinter as tk
from tkinter import font

MINT, INK, DIM, KEY = "#94ebcf", "#eff5f1", "#9fadb8", "#fd00fe"
WIDTH, HEIGHT = 332, 132


def emit(kind, **fields):
    sys.stdout.buffer.write(json.dumps({"type": kind, **fields}).encode("utf-8") + b"\n")
    sys.stdout.buffer.flush()


def read_frames(frames, stream):
    try:
        for raw in stream:
            event = json.loads(raw)
            if event.get("type") == "shutdown":
                break
            if event.get("type") == "state":
                frames.put(event)
    finally:
        frames.put(None)


def rounded(c, w, h, radius, color):
    c.create_rectangle(radius, 0, w - radius, h, width=0, fill=color)
    c.create_rectangle(0, radius, w, h - radius, width=0, fill=color)
    for x in (0, w - 2 * radius):
        for y in (0, h - 2 * radius):
            c.create_oval(x, y, x + 2 * radius, y + 2 * radius, width=0, fill=color)


TOOLS = [(20, 105, "mixer", "Микшер"), (111, 210, "workshop", "Workshop"),
         (216, 312, "restore", "К NOVA")]


def paint(c, state, fonts, shell=False):
    c.delete("all")
    rounded(c, WIDTH, HEIGHT + (44 if shell else 0), 24, "#19222d")
    c.create_oval(21, 21, 111, 111, width=5, outline="#344357")
    progress = min(1, max(0, state.get("position", 0) / max(1, state.get("duration", 0))))
    if progress:
        c.create_arc(21, 21, 111, 111, start=90, extent=-359.99 * progress,
                     width=5, outline=MINT, style="arc")
    angle = progress * math.tau
    x, y = 66 + 45 * math.sin(angle), 66 - 45 * math.cos(angle)
    c.create_oval(x-4, y-4, x+4, y+4, fill=INK, width=0)
    c.create_oval(37, 37, 95, 95, fill=MINT, width=0)
    if state.get("playing"):
        for left in (58, 69):
            c.create_rectangle(left, 56, left+5, 76, fill="#17252b", width=0)
    else:
        c.create_polygon(60, 54, 60, 78, 78, 66, fill="#17252b")
    for i, (text, y, color) in enumerate((
        (state.get("time", "")[:5] or "—", 40, INK),
        (state.get("track") or "Музыка на паузе", 78, MINT),
        (state.get("artist") or "Медиаплеер Windows", 100, DIM),
    )):
        text = " ".join(text.split())[:70]
        if fonts[i].measure(text) > 178:
            while text and fonts[i].measure(text + "…") > 178:
                text = text[:-1]
            text += "…"
        c.create_text(131, y, anchor="w", font=fonts[i], text=text, fill=color)
    for x in (289, 296, 303):
        c.create_oval(x, 26, x+3, 29, fill=DIM, width=0)
    if shell:
        for left, right, key, title in TOOLS:
            c.create_line(left+14, 142, right-14, 142, fill="#283745", width=30, capstyle="round")
            c.create_text((left+right)/2, 142, font=fonts[2], text=title,
                          fill=MINT if key == "restore" else INK)


def run():
    # The reader may still be awaiting input at window close. Use a private buffer.
    stream = open(sys.stdin.fileno(), "rb", closefd=False)
    init = json.loads(stream.readline())
    if init.get("type") != "init" or init.get("api") != 1:
        return 1
    shell = init.get("kind") == "shell"
    root = tk.Tk()
    root.withdraw()
    root.title("Orbit Shell · NOVA" if shell else "Орбита · NOVA")
    root.overrideredirect(True)
    root.attributes("-transparentcolor", KEY)
    height = HEIGHT + (44 if shell else 0)
    root.geometry(f"{WIDTH}x{height}+{max(0, (root.winfo_screenwidth()-WIDTH)//2)}+64")
    canvas = tk.Canvas(root, bg=KEY, highlightthickness=0)
    canvas.pack(fill="both", expand=True)
    fonts = [font.Font(family="Segoe UI", size=-size, weight=weight)
             for size, weight in [(36, "bold"), (15, "bold"), (13, "normal")]]
    drag = None
    active = None

    def close():
        if shell:
            emit("command", name="restore_shell")
            root.after(750, root.destroy)
        else:
            root.destroy()

    root.protocol("WM_DELETE_WINDOW", close)
    root.bind("<Alt-F4>", lambda ev: close())

    def button(ev):
        if (ev.x-66)**2 + (ev.y-66)**2 <= 29**2:
            return "play"
        if shell and 127 <= ev.y <= 157:
            return next((key for x1, x2, key, _ in TOOLS if x1 <= ev.x <= x2), None)
        return None

    def start(ev):
        nonlocal drag, active
        active = button(ev)
        drag = None if active else (ev.x, ev.y)

    def move(ev):
        if drag:
            root.geometry(f"+{ev.x_root-drag[0]}+{ev.y_root-drag[1]}")

    def release(ev):
        nonlocal drag, active
        if active and button(ev) == active:
            if active == "restore":
                close()
            else:
                emit("command", name=active)
        drag = active = None

    canvas.bind("<ButtonPress-1>", start)
    canvas.bind("<B1-Motion>", move)
    canvas.bind("<ButtonRelease-1>", release)
    canvas.bind("<Motion>", lambda ev: canvas.configure(cursor="hand2" if button(ev) else "fleur"))
    frames = queue.Queue(maxsize=8)
    last = {}

    def refresh():
        nonlocal last
        latest = last
        while True:
            try:
                frame = frames.get_nowait()
            except queue.Empty:
                break
            if frame is None:
                root.destroy()
                return
            latest = frame
        if latest != last:
            if latest.get("visible"):
                paint(canvas, latest, fonts, shell)
                if not last.get("visible"):
                    root.deiconify()
            else:
                root.withdraw()
            last = latest
        root.after(150, refresh)

    def ping():
        emit("ping")
        root.after(3000, ping)

    emit("ready")
    if shell:
        paint(canvas, {}, fonts, shell)
        root.update_idletasks()
        emit("view", layout="external")
    threading.Thread(target=read_frames, args=(frames, stream), daemon=True).start()
    root.after(3000, ping)
    refresh()
    root.mainloop()
    return 0


if __name__ == "__main__":
    sys.exit(run())
