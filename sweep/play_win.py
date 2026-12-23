import ctypes, os, re, subprocess, sys, time
from PIL import ImageGrab
exe, name, secs, out = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4]
os.makedirs(out, exist_ok=True); log = f"{out}/{name}.txt"
p = subprocess.Popen([exe], stdout=open(log, "wb"), stderr=subprocess.STDOUT); t = time.time()
text = lambda: open(log, "rb").read().decode("utf8", "replace")
while time.time() - t < secs and p.poll() is None and not re.search("SWEEP DONE|ALL DONE", text()): time.sleep(2)
time.sleep(2); ImageGrab.grab().convert("RGB").save(f"{out}/{name}.jpg")
s = text(); steps = [l for l in s.splitlines() if "STEP" in l]
print(name, "last:", steps[-1][:150] if steps else "NO STEPS", "| done" if re.search("SWEEP DONE|ALL DONE", s) else "| ran out of time", round(time.time() - t), "s")
if p.poll() is not None: print("PROBLEM: it quit, code", p.poll())
for l in s.splitlines():
    if re.search("panicked|isn't a command|refused|overflowed|stopped because", l): print("PROBLEM?", l[:300])
if not steps: print(s[-3000:])
p.kill()
