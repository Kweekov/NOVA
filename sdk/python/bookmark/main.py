"""NOVA 10 • a complete, single-file Python mod. Protocol traffic only on stdout."""
import json
import sys
import threading


def stamp(seconds):
    return f"{seconds // 60}:{seconds % 60:02d}"


class Bookmark:
    def __init__(self):
        self.track = ""
        self.identity = None
        self.duration = self.position = 0
        self.mark = None

    def handle(self, event):
        """Return a JSON message or None. No I/O in this function."""
        if event["type"] == "state":
            self.track = event.get("track") or ""
            self.duration = max(0, int(event.get("duration", 0)))
            self.position = max(0, min(int(event.get("position", 0)), self.duration))
            identity = self.track, event.get("artist", ""), self.duration
            if identity != self.identity:
                self.mark = None
                self.identity = identity
        elif event["type"] == "click" and self.duration:
            if event.get("key") == "mark":
                self.mark = self.position
            elif event.get("key") == "jump" and self.mark is not None:
                return {"type": "command", "name": "seek", "value": self.mark}
            elif event.get("key") == "clear":
                self.mark = None
            else:
                return None
        elif event["type"] != "init":
            return None
        rows = [{"type": "heading", "text": self.track[:40] or "Метка трека"}]
        if self.duration:
            rows.append({"type": "progress", "label": stamp(self.position),
                         "value": round(100 * self.position / self.duration)})
            items = [{"key": "mark", "label": "Запомнить"}]
            if self.mark is not None:
                items += [{"key": "jump", "label": "К " + stamp(self.mark)},
                          {"key": "clear", "label": "Сброс"}]
            rows.append({"type": "buttons", "items": items})
        else:
            rows.append({"type": "text", "text": "Нужен трек с известной длительностью"})
        return {"type": "view", "title": "Метка трека", "accent": "#AACFFF", "rows": rows}


def run(app):
    lock = threading.Lock()
    done = threading.Event()

    def send(msg):
        with lock:
            sys.stdout.buffer.write(json.dumps(msg, ensure_ascii=False).encode("utf-8") + b"\n")
            sys.stdout.buffer.flush()

    def ping():
        while not done.wait(3):
            send({"type": "ping"})

    src = sys.stdin.buffer
    init = json.loads(src.readline())
    if init.get("type") != "init" or init.get("api") != 1:
        return 1
    send({"type": "ready"})
    worker = threading.Thread(target=ping)
    worker.start()
    try:
        previous = app.handle(init)
        send(previous)
        for raw in src:
            event = json.loads(raw)
            if event["type"] == "shutdown":
                break
            msg = app.handle(event)
            if msg is None:
                continue
            if msg["type"] == "view":
                if msg == previous:
                    continue
                previous = msg
            send(msg)
    finally:
        done.set()
        worker.join()
    return 0


if __name__ == "__main__":
    sys.exit(run(Bookmark()))
