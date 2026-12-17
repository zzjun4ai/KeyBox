"""Windows mouse/keyboard AND visible-frame regression; isolated acceptance build."""
import ctypes
import os
import subprocess
import time
from ctypes import wintypes as W
from pathlib import Path

root = Path(__file__).resolve().parents[1]
user32 = ctypes.windll.user32
user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
user32.SetForegroundWindow.argtypes = [W.HWND]
user32.GetForegroundWindow.restype = W.HWND
user32.LoadKeyboardLayoutW.restype = W.HANDLE
output = root / 'target' / 'physical-input-acceptance'
output.mkdir(exist_ok=True)
exe = os.environ.get('KEYBOX_INPUT_TEST_EXE', str(root / 'target/release/keybox.exe'))


def capture(path, x, y, width, height):
    script = f"""Add-Type -AssemblyName System.Drawing
$b=[Drawing.Bitmap]::new({width},{height})
$g=[Drawing.Graphics]::FromImage($b)
$g.CopyFromScreen({x},{y},0,0,$b.Size)
$b.Save('{path}'); $g.Dispose(); $b.Dispose()
"""
    subprocess.run(['powershell.exe', '-NoProfile', '-Command', script], check=True,
                   creationflags=subprocess.CREATE_NO_WINDOW)


def differences(first, second):
    script = f"""Add-Type -AssemblyName System.Drawing
$a=[Drawing.Bitmap]::new('{first}'); $b=[Drawing.Bitmap]::new('{second}')
$n=0; for($x=0;$x -lt $a.Width;$x++) {{ for($y=0;$y -lt $a.Height;$y++) {{
if($a.GetPixel($x,$y).ToArgb() -ne $b.GetPixel($x,$y).ToArgb()) {{ $n++ }}
}} }}; $a.Dispose(); $b.Dispose(); Write-Output $n
"""
    return int(subprocess.check_output(['powershell.exe', '-NoProfile', '-Command', script],
                                      creationflags=subprocess.CREATE_NO_WINDOW, text=True).strip())


handshake = subprocess.check_output([exe, '--native-acceptance-check'],
                                    creationflags=subprocess.CREATE_NO_WINDOW, text=True)
assert 'KEYBOX_NATIVE_ACCEPTANCE=1' in handshake, 'build with --features native-acceptance first'

for existing in (False, True):
    case = 'unlock' if existing else 'create'
    args = [exe, '--input-smoke-test', '--submit-smoke']
    if existing:
        args.append('--existing-vault')
    process = subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                               creationflags=subprocess.CREATE_NO_WINDOW)
    try:
        handles = []

        @ctypes.WINFUNCTYPE(ctypes.c_bool, W.HWND, W.LPARAM)
        def visit(hwnd, _):
            pid = W.DWORD()
            user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            if pid.value == process.pid and user32.IsWindowVisible(hwnd):
                handles.append(hwnd)
            return True

        for _ in range(60):
            user32.EnumWindows(visit, 0)
            if handles:
                break
            time.sleep(.1)
        assert handles, 'fixture window did not open'
        hwnd = handles[0]
        time.sleep(.5)
        user32.keybd_event(18, 0, 0, 0)
        user32.SetForegroundWindow(hwnd)
        user32.keybd_event(18, 0, 2, 0)
        time.sleep(.3)
        assert user32.GetForegroundWindow() == hwnd, 'fixture is not foreground'
        user32.PostMessageW(hwnd, 0x50, 0, user32.LoadKeyboardLayoutW('00000409', 0))
        time.sleep(.3)
        client = W.RECT()
        user32.GetClientRect(hwnd, ctypes.byref(client))
        scale = user32.GetDpiForWindow(hwnd) / 96
        center_x = client.right // 2
        input_y = round(client.bottom / 2 + (28 if existing else -14) * scale)

        def screen(x, y):
            point = W.POINT(round(x), round(y))
            user32.ClientToScreen(hwnd, ctypes.byref(point))
            return point

        def click(x, y):
            assert user32.GetForegroundWindow() == hwnd, 'focus moved outside fixture'
            point = screen(x, y)
            user32.SetCursorPos(point.x, point.y)
            time.sleep(.1)
            user32.mouse_event(2, 0, 0, 0, 0)
            time.sleep(.06)
            user32.mouse_event(4, 0, 0, 0, 0)
            time.sleep(.2)

        def press(vk):
            assert user32.GetForegroundWindow() == hwnd, 'focus moved outside fixture'
            user32.keybd_event(vk, 0, 0, 0)
            time.sleep(.025)
            user32.keybd_event(vk, 0, 2, 0)
            time.sleep(.04)

        def type_text(text):
            for char in text:
                press(ord(char.upper()))

        # These crops contain only blank canvas or newly entered fixture characters.
        point = screen(center_x - 155 * scale, input_y - 8 * scale)
        crop = (point.x, point.y, round(150 * scale), round(16 * scale))
        before = output / f'{case}-empty.png'
        after = output / f'{case}-typed.png'
        capture(before, *crop)
        click(center_x, input_y)
        type_text('fixture123')
        time.sleep(.3)
        capture(after, *crop)
        changed = differences(before, after)
        assert changed > 40, f'{case}: input state may change but text frame is stale ({changed} pixels)'
        if not existing:
            click(center_x, input_y + 73 * scale)
            type_text('fixture123')
        click(center_x, input_y + (53 if existing else 126) * scale)
        time.sleep(.6)
        # A workspace transition must also become visible without a resize.
        capture(output / f'{case}-workspace.png', *crop)
        assert differences(after, output / f'{case}-workspace.png') > 40, 'workspace frame did not update'
        stdout, stderr = process.communicate(timeout=30)
        assert 'NATIVE_INPUT_SMOKE=true' in stdout, stdout + stderr
        print(f'{case}: physical mouse, keyboard, visible text and workspace transition passed ({changed} pixels)')
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
