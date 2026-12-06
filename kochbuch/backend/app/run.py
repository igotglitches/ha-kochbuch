"""Add-on entry point.

uvicorn re-raises SIGTERM after a graceful shutdown, so the process ends with
exit code 143 and the Supervisor warns "did not handle SIGTERM". We shut down
just as gracefully but exit with 0.
"""

from __future__ import annotations

import contextlib
import os
import signal
import threading

import uvicorn

from .main import create_app


class Server(uvicorn.Server):
    @contextlib.contextmanager
    def capture_signals(self):
        if threading.current_thread() is not threading.main_thread():
            yield
            return
        sigs = [signal.SIGINT, signal.SIGTERM]
        original = {sig: signal.signal(sig, self.handle_exit) for sig in sigs}
        try:
            yield
        finally:
            for sig, handler in original.items():
                signal.signal(sig, handler)
            # deliberately no re-raise: graceful shutdown -> exit code 0


def main() -> None:
    config = uvicorn.Config(
        create_app(),
        host=os.environ.get("KOCHBUCH_HOST", "0.0.0.0"),
        port=int(os.environ.get("KOCHBUCH_PORT", "8099")),
        proxy_headers=True,
        forwarded_allow_ips="*",
    )
    Server(config).run()


if __name__ == "__main__":
    main()
