"""Exercise a real terminal/console rather than treating a redirected pipe as interactive."""
import errno
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

PROMPT = b"Press Enter to exit..."


def interactive_environment(environment=None):
    env = dict(os.environ if environment is None else environment)
    for name in ("CI", "GITHUB_ACTIONS", "AGENT_WORK_KIT_INSTALLER_NESTED"):
        env.pop(name, None)
    return env


def windows_console(pid, action):
    import ctypes
    from ctypes import wintypes

    class KeyEvent(ctypes.Structure):
        _fields_ = [("down", wintypes.BOOL), ("repeat", wintypes.WORD),
                    ("virtual_key", wintypes.WORD), ("scan_code", wintypes.WORD),
                    ("character", wintypes.WCHAR), ("control_state", wintypes.DWORD)]

    class InputRecord(ctypes.Structure):
        _fields_ = [("type", wintypes.WORD), ("event", KeyEvent)]

    api = ctypes.WinDLL("kernel32", use_last_error=True)
    api.FreeConsole()
    api.AttachConsole.argtypes = [wintypes.DWORD]
    api.AttachConsole.restype = wintypes.BOOL
    if not api.AttachConsole(pid):
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        api.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
        api.CreateFileW.restype = wintypes.HANDLE
        api.CloseHandle.argtypes = [wintypes.HANDLE]
        if action == "read":
            class Coord(ctypes.Structure):
                _fields_ = [("x", wintypes.SHORT), ("y", wintypes.SHORT)]

            class SmallRect(ctypes.Structure):
                _fields_ = [(name, wintypes.SHORT) for name in ("left", "top", "right", "bottom")]

            class ScreenInfo(ctypes.Structure):
                _fields_ = [("size", Coord), ("cursor", Coord), ("attributes", wintypes.WORD),
                            ("window", SmallRect), ("maximum", Coord)]

            api.GetConsoleScreenBufferInfo.argtypes = [wintypes.HANDLE, ctypes.POINTER(ScreenInfo)]
            api.ReadConsoleOutputCharacterW.argtypes = [
                wintypes.HANDLE, wintypes.LPWSTR, wintypes.DWORD, Coord, ctypes.POINTER(wintypes.DWORD)
            ]
            handle = api.CreateFileW("CONOUT$", 0x80000000, 3, None, 3, 0, None)
            if handle == ctypes.c_void_p(-1).value:
                raise ctypes.WinError(ctypes.get_last_error())
            try:
                info = ScreenInfo()
                if not api.GetConsoleScreenBufferInfo(handle, ctypes.byref(info)):
                    raise ctypes.WinError(ctypes.get_last_error())
                size = info.size.x * (info.window.bottom - info.window.top + 1)
                buffer = ctypes.create_unicode_buffer(size)
                count = wintypes.DWORD()
                if not api.ReadConsoleOutputCharacterW(
                    handle, buffer, size, Coord(0, info.window.top), ctypes.byref(count)
                ):
                    raise ctypes.WinError(ctypes.get_last_error())
                rows = [buffer[offset:offset + info.size.x].rstrip()
                        for offset in range(0, count.value, info.size.x)]
                sys.stdout.buffer.write("\n".join(rows).encode("utf-8", errors="replace"))
            finally:
                api.CloseHandle(handle)
            return
        api.WriteConsoleInputW.argtypes = [wintypes.HANDLE, ctypes.POINTER(InputRecord),
                                          wintypes.DWORD, ctypes.POINTER(wintypes.DWORD)]
        api.WriteConsoleInputW.restype = wintypes.BOOL
        records = (InputRecord * 2)(
            InputRecord(1, KeyEvent(True, 1, 13, 28, "\r", 0)),
            InputRecord(1, KeyEvent(False, 1, 13, 28, "\r", 0)),
        )
        count = wintypes.DWORD()
        handle = api.CreateFileW("CONIN$", 0xC0000000, 3, None, 3, 0, None)
        if handle == ctypes.c_void_p(-1).value:
            raise ctypes.WinError(ctypes.get_last_error())
        try:
            if not api.WriteConsoleInputW(handle, records, 2, ctypes.byref(count)) or count.value != 2:
                raise ctypes.WinError(ctypes.get_last_error())
        finally:
            api.CloseHandle(handle)
    finally:
        api.FreeConsole()


def run_console(entry, options, env, *, expect_pause, before_enter=None, timeout=45,
                terminal_output=False, observe=None):
    """Observe terminal output or a redirected log and release a final prompt with Enter."""
    windows = sys.platform == "win32"
    with tempfile.TemporaryDirectory(prefix="installer-console-") as directory:
        output = Path(directory) / "output.txt"
        master = None
        if windows:
            command = f'"{os.environ["ComSpec"]}" /D /S /C ""{entry}"'
            command += " " + subprocess.list2cmdline(list(options)) if options else ""
            if not terminal_output:
                command += f' > "{output}" 2>&1'
            process = subprocess.Popen(command + '"', env=env, creationflags=subprocess.CREATE_NEW_CONSOLE)
        else:
            import fcntl
            import pty
            import struct
            import termios
            master, slave = pty.openpty()
            os.set_blocking(master, False)
            try:
                fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 100, 0, 0))
                with output.open("wb") as log:
                    process = subprocess.Popen(["/bin/bash", str(entry), *options], env=env,
                                               stdin=slave, stdout=slave if terminal_output else log,
                                               stderr=subprocess.STDOUT)
            finally:
                os.close(slave)
        try:
            deadline = time.monotonic() + timeout
            sent = False
            data = b""
            while time.monotonic() < deadline:
                if not terminal_output:
                    data = output.read_bytes() if output.exists() else b""
                elif windows and process.poll() is None:
                    snapshot = subprocess.run(
                        [sys.executable, str(Path(__file__).resolve()), str(process.pid), "read"],
                        capture_output=True, timeout=10,
                    )
                    if snapshot.returncode == 0:
                        data = snapshot.stdout
                    elif process.poll() is None and sent:
                        snapshot.check_returncode()
                elif not windows:
                    while True:
                        try:
                            chunk = os.read(master, 65536)
                        except BlockingIOError:
                            break
                        except OSError as error:
                            if error.errno != errno.EIO:
                                raise
                            break
                        if not chunk:
                            break
                        data += chunk
                if observe and process.poll() is None:
                    observe(data)
                if PROMPT in data and not sent:
                    if not expect_pause:
                        raise AssertionError(f"unexpected pause: {data!r}")
                    if process.poll() is not None:
                        raise AssertionError("installer exited without waiting for Enter")
                    if before_enter:
                        before_enter()
                    if windows:
                        subprocess.run([sys.executable, str(Path(__file__).resolve()), str(process.pid), "enter"],
                                       check=True, timeout=10)
                    else:
                        os.write(master, b"\n")
                    sent = True
                code = process.poll()
                if code is not None:
                    if not terminal_output:
                        data = output.read_bytes() if output.exists() else b""
                    if sent != expect_pause or data.count(PROMPT) != int(expect_pause):
                        raise AssertionError(f"incorrect prompt count: {data!r}")
                    return code, data
                time.sleep(0.1)
            raise TimeoutError(f"installer console did not finish: {data!r}")
        finally:
            if process.poll() is None:
                if windows:
                    subprocess.run(["taskkill", "/PID", str(process.pid), "/T", "/F"],
                                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=10)
                else:
                    process.kill()
                process.wait(timeout=10)
            if master is not None:
                os.close(master)


if __name__ == "__main__":
    windows_console(int(sys.argv[1]), sys.argv[2])
