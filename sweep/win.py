import ctypes, glob, os, subprocess, sys, time
from ctypes import wintypes
from PIL import ImageGrab
u = ctypes.windll.user32
u.SetProcessDPIAware()
gex, proj, shots = sys.argv[1:4]
os.makedirs(shots, exist_ok=True)
def shot(n): im = ImageGrab.grab(); im.convert("RGB").save(f"{shots}/{n}.jpg"); return im.convert("RGB")
if os.environ.get("FROM_OLD"):
    size = os.path.getsize(gex); p = subprocess.Popen([gex]); t = time.time()
    while time.time() - t < 300 and os.path.getsize(gex) == size: time.sleep(2)
    print("updated itself" if os.path.getsize(gex) != size else "PROBLEM: no update", round(time.time() - t), "s"); time.sleep(20); shot("0-updated")
    subprocess.run(["taskkill", "/F", "/IM", os.path.basename(gex)]); time.sleep(3)
p = subprocess.Popen([gex, proj]); time.sleep(25); shot("0-start")
found = []
@ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)
def each(h, _):
    pid = wintypes.DWORD(); u.GetWindowThreadProcessId(h, ctypes.byref(pid))
    if pid.value == p.pid and u.IsWindowVisible(h): found.append(h)
    return True
u.EnumWindows(each, 0); 
def info(h):
    b = ctypes.create_unicode_buffer(200); u.GetWindowTextW(h, b, 200); r = wintypes.RECT(); u.GetWindowRect(h, ctypes.byref(r)); return b.value, r.left, r.top, r.right, r.bottom
for x in found: print("window", x, info(x), "front" if x == u.GetForegroundWindow() else "")
h = next((x for x in found if info(x)[0] and info(x)[1] > 0), found[0]); print("using", h)
W, H = 1024, 768
print("moved", u.SetWindowPos(h, 0, 0, 0, W, H, 0x0044)); time.sleep(3)
u.SetForegroundWindow(h); r = wintypes.RECT(); u.GetClientRect(h, ctypes.byref(r)); print("client", r.right, r.bottom, "screen", u.GetSystemMetrics(0), u.GetSystemMetrics(1))
def click(x, y):
    u.SetCursorPos(x, y); time.sleep(.4); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.15); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.7)
shot("1-ready"); click(10, 12); shot("2-menu"); click(70, 230); time.sleep(1.5); shot("3-export")
files = lambda: {f: os.path.getsize(f) for f in glob.glob(proj + "/export/*") if os.path.isfile(f) and not f.endswith(".part")}
for n, (a, b) in enumerate([(364, 364), (364, 505), (441, 364), (441, 525), (496, 364), (496, 531), (547, 364), (547, 507)]):
    click(a, 229); click(b, 253); u.SetCursorPos(700, 700); time.sleep(3); im = shot("q")
    ys = [y for y in range(345, 520) if im.getpixel((312, y))[2] > 120 and im.getpixel((312, y))[0] < 60]
    if not ys: print("PROBLEM: no Export button", a, b); shot(f"4-{n}"); continue
    print("button at", ys[0], ys[-1]); before = files(); click(340, ys[0] + 9); u.SetCursorPos(700, 700); t = time.time()
    while time.time() - t < 150:
        time.sleep(1)
        new = [f for f in files() if f not in before]
        if new: s = files()[new[0]]; time.sleep(3)
        if new and files()[new[0]] == s and not glob.glob(proj + "/export/.gex-export*"): break
    shot(f"4-{n}"); print(a, b, [f"{os.path.basename(x)} {files()[x]}" for x in new] or "PROBLEM: nothing made", round(time.time() - t))
print("still open" if p.poll() is None else f"PROBLEM: GEX quit {p.poll()}")
p.kill()
