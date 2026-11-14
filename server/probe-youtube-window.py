"""Launch only the official-player window; no room, microphone or group code."""
import json, pathlib, queue, subprocess, threading, time, os
root = pathlib.Path(__file__).resolve().parent.parent
folder = root / 'server/runtime/youtube-window-test'
folder.mkdir(exist_ok=True)
exe = folder / 'la-taverne-native.exe'
import shutil
shutil.copy2(root / 'target/release/la-taverne-native.exe', exe)
env = os.environ.copy()
env['TAVERNE_NATIVE_DATA'] = str(folder / 'profile')
child = subprocess.Popen([str(exe), '--youtube-player'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding='utf-8', env=env)
events = queue.Queue()
def reader():
    for line in child.stdout:
        try: events.put(json.loads(line))
        except ValueError: pass
threading.Thread(target=reader, daemon=True).start()
records = []
start = time.monotonic()
try:
    while time.monotonic() - start < 90 and child.poll() is None:
        elapsed = time.monotonic()-start
        child.stdin.write(json.dumps(dict(id='v1tW5sBiiQQ',position=0,paused=35<elapsed<40,host=True,volume=0))+'\n')
        child.stdin.flush()
        time.sleep(1)
        while not events.empty():
            event = events.get()
            records.append(event)
            print(json.dumps(event), flush=True)
        (folder/'events.json').write_text(json.dumps(records,indent=2),encoding='utf-8')
finally:
    child.stdin.close()
    try: child.wait(timeout=5)
    except subprocess.TimeoutExpired: child.kill(); child.wait()
print('PLAYER TEST FINISHED', flush=True)
