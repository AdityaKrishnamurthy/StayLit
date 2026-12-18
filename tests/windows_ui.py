"""Optional Windows smoke tests. Launch only the debug simulation on an isolated desktop."""
import ctypes as c
import time
import os
from pathlib import Path
u = c.WinDLL('user32', use_last_error=True)
u.SetProcessDPIAware()
u.CreateDesktopW.restype = c.c_void_p
name = 'StayLitTest_' + str(os.getpid())
desk = u.CreateDesktopW(name, None, None, 0, 511, None)
if not desk or not u.SetThreadDesktop(c.c_void_p(desk)):
    raise OSError(c.get_last_error())
import win32gui as g, win32ui, win32process as wp, win32api as api, win32event as ev
from PIL import Image
root = Path(__file__).resolve().parents[1]
os.environ['STAYLIT_TEST_BATTERY'] = '30'
exe = root / 'target/debug/staylit.exe'
if not exe.is_file() or 'StayLit - Simulation'.encode('utf-16-le') not in exe.read_bytes():
    raise RuntimeError('Build the StayLit simulation with cargo build first.')
si = wp.STARTUPINFO()
si.lpDesktop = name
proc, th, pid, tid = wp.CreateProcess(str(exe), None, None, None, 0, 0, None, str(root), si)

def windows():
    w = []

    def add(h, l):
        if wp.GetWindowThreadProcessId(h)[1] == pid:
            w.append((h, g.GetWindowText(h)))
    g.EnumWindows(add, None)
    return w

def find(title):
    for _ in range(80):
        for x, t in windows():
            if t == title:
                return x
        time.sleep(0.025)
    raise RuntimeError((title, windows(), wp.GetExitCodeProcess(proc)))

def item(i, parent=None):
    return g.GetDlgItem(parent or h, i)

def label(i, parent=None):
    buf = c.create_unicode_buffer(256)
    u.SendMessageW(item(i, parent), 13, 256, buf)
    return buf.value

def send(i, txt):
    g.SendMessage(item(i), 12, 0, str(txt))

def click(i, parent=None):
    g.SendMessage(item(i, parent), 245, 0, 0)
    time.sleep(0.04)

def post(i, parent=None):
    g.PostMessage(item(i, parent), 245, 0, 0)

def slide(i, value, parent=None):
    g.SendMessage(item(i, parent), 1029, 1, value)
    g.SendMessage(parent or h, 276, 0, item(i, parent))

def drag(i, parent=None):
    """Drag the native thumb both ways and verify its reported position changes."""
    slider = item(i, parent)
    old = g.SendMessage(slider, 1024, 0, 0)
    width, height = g.GetClientRect(slider)[2:]
    margin = round(height * 0.4)
    end = {141: 152, 114: 1440, 208: 100}[i]
    start = round(margin + (width - 2 * margin) * (old - 1) / (end - 1))
    y = height // 2
    g.SendMessage(slider, 0x201, 1, start | y << 16)
    for target in (width - 26, 30, width // 2):
        step = 6 if target >= start else -6
        for x in range(start, target, step):
            g.SendMessage(slider, 0x200, 1, x | y << 16)
            g.UpdateWindow(slider)
        g.SendMessage(slider, 0x200, 1, target | y << 16)
        value = g.SendMessage(slider, 1024, 0, 0)
        expected = (target - margin) / (width - 2 * margin)
        assert abs((value - 1) / (end - 1) - expected) < 0.06, (i, target, value, width)
        start = target
    g.SendMessage(slider, 0x202, 0, start | y << 16)
    slide(i, old, parent)

def shot(x, name):
    folder = os.getenv('STAYLIT_QA_OUTPUT')
    if not folder:
        return
    time.sleep(0.15)
    _, _, w, t = g.GetClientRect(x)
    dc = win32ui.CreateDCFromHandle(g.GetDC(x))
    mem = dc.CreateCompatibleDC()
    bmp = win32ui.CreateBitmap()
    bmp.CreateCompatibleBitmap(dc, w, t)
    mem.SelectObject(bmp)
    u.PrintWindow(x, mem.GetSafeHdc(), 3)
    Image.frombytes('RGB', (w, t), bmp.GetBitmapBits(True), 'raw', 'BGRX').save(Path(folder) / (name + '.png'))

def tray(n):
    g.SendMessage(h, 32823, n, 0)

def choose(i, ch):
    if i:
        post(i)
    else:
        g.PostMessage(h, 32801, 1, 517)
    for _ in range(50):
        menus = [x for x, title in windows() if g.GetClassName(x) == '#32768']
        if menus:
            break
        time.sleep(0.02)
    assert menus, windows()
    m = menus[0]
    g.PostMessage(m, 258, ord(ch), 1)
    time.sleep(0.16)
    if ch == 's' and g.IsWindow(m) and g.IsWindowVisible(m):
        g.PostMessage(m, 258, ord(ch), 1)
        time.sleep(0.1)
    if g.IsWindow(m) and g.IsWindowVisible(m):
        g.PostMessage(m, 256, 13, 1)
        time.sleep(0.16)
try:
    h = find('StayLit - Simulation')
    time.sleep(0.25)
    assert label(117) == 'Start shutdown' and label(107) == '01:00:00'
    assert label(142) == '00:30:00'
    assert g.IsWindowEnabled(item(117))
    print('Fresh launch, no timers armed')
    post(161)
    settings = find('StayLit settings')
    click(203, settings)
    drag(208, settings)
    slide(208, 35, settings)
    assert label(209, settings) == '35%'
    assert label(103) == 'Off' and 'battery' in label(102).lower(), label(102)
    click(206, settings)
    assert label(103) == 'On'
    click(206, settings)
    slide(208, 22, settings)
    assert label(103) == 'On'
    click(211, settings)
    assert label(211, settings) == 'Off'
    click(211, settings)
    shot(settings, 'options')
    click(216, settings)
    drag(114)
    drag(141)
    print('Lock, power and battery sliders dragged in both directions')
    shot(h, 'day')
    print('Settings, theme, notifications and battery cutoff passed')
    click(111)
    click(117)
    assert label(107) == '00:30:00'
    click(112)
    assert label(107) == '00:30:00' and label(117) == 'Apply changes'
    shot(h, 'replacement')
    click(117)
    assert label(107) == '01:00:00', label(107)
    click(143)
    click(125)
    assert label(125) == 'Resume'
    frozen = label(107)
    deadline = time.monotonic() + 2
    while label(142) == '00:30:00' and time.monotonic() < deadline:
        time.sleep(0.05)
    assert label(107) == frozen and label(142) == '00:29:59', (label(107), label(142))
    click(125)
    click(148)
    assert label(148) == 'Resume'
    click(148)
    g.SendMessage(h, 274, 61472, 0)
    assert not g.IsWindowVisible(h)
    before = label(107)
    time.sleep(1.18)
    assert before != label(107)
    g.SendMessage(h, 32801, 1, 514)
    assert g.IsWindowVisible(h)
    print('30 min -> 1 hour, independent pause/resume, minimize and restore passed')
    g.SendMessage(h, 16, 0, 0)
    assert not g.IsWindowVisible(h)
    tray(613)
    assert label(107) == '01:00:00'
    tray(512)
    assert label(142) == '00:30:00'
    tray(502)
    assert label(142) == '00:35:00'
    tray(601)
    assert label(125) == 'Resume'
    tray(603)
    assert label(117) == 'Start shutdown' and label(143) != 'Start lock'
    tray(402)
    assert label(103) == 'Off'
    tray(402)
    tray(400)
    assert g.IsWindowVisible(h)
    click(120)
    assert label(143) == 'Start lock' and label(117) == 'Start shutdown' and (label(103) == 'Off')
    print('Tray commands, independent cancellation and Cancel all passed')
    click(151)
    send(152, 23)
    send(153, 55)
    send(154, 0)
    assert '23:55' in label(142)
    click(163)
    send(131, 23)
    send(133, 59)
    send(135, 45)
    assert label(107) == '23:59:45'
    shot(h, 'clock')
    send(131, 25)
    assert not g.IsWindowEnabled(item(117))
    send(131, 22)
    assert g.IsWindowEnabled(item(117))
    click(143)
    click(117)
    assert label(106) == 'Time left' and label(140) == 'Lock in'
    click(149)
    click(118)
    click(150)
    click(162)
    slide(114, 1440)
    assert label(107) == '24:00:00'
    send(131, 36)
    send(133, 1)
    send(135, 37)
    assert label(116) == str(36 * 3600 + 97)
    send(152, 7)
    send(153, 13)
    send(154, 12)
    assert label(142) == '07:13:12'
    print('Clock scheduling, validation, custom times and exact totals passed')
    send(116, 6)
    click(117)
    g.SendMessage(h, 16, 0, 0)
    time.sleep(3.4)
    alert = find('StayLit')
    assert 'Shutdown' in label(301, alert)
    assert g.IsWindowVisible(alert)
    shot(alert, 'warn')
    click(302, alert)
    assert label(107).startswith('00:05:'), label(107)
    tray(400)
    click(118)
    print('Background warning and five-minute snooze passed')
    post(161)
    settings = find('StayLit settings')
    click(204, settings)
    click(216, settings)
    click(146)
    click(143)
    click(113)
    click(117)
    shot(h, 'night')
    click(118)
    for ch, name in [('h', 'Hibernate'), ('r', 'Restart'), ('s', 'Sleep')]:
        choose(105, ch)
        assert label(105) == name, (ch, label(105))
        click(117)
        assert name in label(108)
        click(118)
    choose(160, 'l')
    click(117)
    print('Action and appearance menus passed')
    g.SendMessage(h, 16, 0, 0)
    choose(0, 'e')
    assert ev.WaitForSingleObject(proc, 2000) == 0
    assert wp.GetExitCodeProcess(proc) == 0
    print('Tray Exit with two active timer simulations passed')
finally:
    if wp.GetExitCodeProcess(proc) == 259:
        api.TerminateProcess(proc, 2)
