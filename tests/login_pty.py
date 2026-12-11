# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (C) 2026 Jason Ish

"""Verify Ctrl+C at the hidden prompt without a shell restoring the terminal."""

import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import termios
import time


with tempfile.TemporaryDirectory() as config:
    master, slave = os.openpty()
    original = termios.tcgetattr(slave)
    assert original[3] & termios.ECHO
    with subprocess.Popen(
        [sys.argv[1], "login"],
        env={**os.environ, "XDG_CONFIG_HOME": config},
        stdin=slave,
        preexec_fn=lambda: os.login_tty(0),
    ) as child:
        try:
            deadline = time.monotonic() + 5
            while termios.tcgetattr(slave)[3] & termios.ECHO:
                assert child.poll() is None, "login exited before disabling echo"
                assert time.monotonic() < deadline, "login never disabled echo"
                time.sleep(0.01)
            os.write(master, b"ebr_partial\x03")
            assert child.wait(timeout=5) == -signal.SIGINT
            assert termios.tcgetattr(slave) == original, "terminal settings changed"
            assert not (Path(config) / "ebxr/api-key").exists()
        finally:
            child.kill()
            os.close(master)
            os.close(slave)
