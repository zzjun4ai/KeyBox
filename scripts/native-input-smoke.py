"""Windows keyboard regression using a temporary vault; debug build only."""
import ctypes
import subprocess
import time
from ctypes import wintypes as W
from pathlib import Path

root = Path(__file__).resolve().parents[1]
user32 = ctypes.windll.user32
handshake = subprocess.check_output([str(root / 'target/debug/keybox.exe'), '--native-acceptance-check'],
                                    creationflags=subprocess.CREATE_NO_WINDOW, text=True)
assert 'KEYBOX_NATIVE_ACCEPTANCE=1' in handshake, 'acceptance build required'

for existing in (False, True):
    args = [str(root / 'target/debug/keybox.exe'), '--input-smoke-test', '--submit-smoke']
    if existing:
        args.append('--existing-vault')
    process = subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    try:
        handles = []
        @ctypes.WINFUNCTYPE(ctypes.c_bool, W.HWND, W.LPARAM)
        def visit(hwnd, _):
            pid = W.DWORD()
            user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            if pid.value == process.pid and user32.IsWindowVisible(hwnd):
                handles.append(hwnd)
            return True
        for _ in range(50):
            user32.EnumWindows(visit, 0)
            if handles:
                break
            time.sleep(.1)
        assert handles, 'fixture window did not open'
        time.sleep(1)
        hwnd = handles[0]
        def press(vk):
            user32.PostMessageW(hwnd, 0x100, vk, 1)
            user32.PostMessageW(hwnd, 0x101, vk, 0xc0000001)
            time.sleep(.06)
        for char in 'fixture123':
            press(ord(char.upper()))
        if not existing:
            press(9)
            for char in 'fixture123':
                press(ord(char.upper()))
        press(13)
        stdout, stderr = process.communicate(timeout=25)
        assert 'NATIVE_INPUT_SMOKE=true' in stdout, stdout + stderr
        print(('unlock existing' if existing else 'create vault') + ': native keyboard, Tab and Enter passed')
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
