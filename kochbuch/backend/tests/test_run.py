import os
import signal
import socket
import subprocess
import sys
import time
from pathlib import Path

import pytest

BACKEND = Path(__file__).resolve().parents[1]


@pytest.mark.skipif(sys.platform == "win32", reason="POSIX signals only (runs in CI)")
def test_sigterm_exits_cleanly_with_code_0(tmp_path):
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    env = {**os.environ, "KOCHBUCH_DATA": str(tmp_path), "KOCHBUCH_HOST": "127.0.0.1", "KOCHBUCH_PORT": str(port)}
    proc = subprocess.Popen([sys.executable, "-m", "app.run"], cwd=BACKEND, env=env)
    try:
        for _ in range(100):
            try:
                socket.create_connection(("127.0.0.1", port), 0.2).close()
                break
            except OSError:
                time.sleep(0.1)
        else:
            pytest.fail("server did not start")
        proc.send_signal(signal.SIGTERM)
        assert proc.wait(timeout=10) == 0
    finally:
        if proc.poll() is None:
            proc.kill()
