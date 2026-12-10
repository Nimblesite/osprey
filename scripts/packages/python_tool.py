"""A stand-in tool written as a Python script that a test hands to code expecting an executable."""
import os
import sys
from pathlib import Path


def python_tool(path: Path, source: str) -> Path:
    """Writes `source` to `path` and returns what to launch: the script itself where a shebang
    runs it, or a `.cmd` launcher through this interpreter on Windows, which runs no shebang."""
    path.write_text("#!/usr/bin/env python3\n" + source)
    path.chmod(0o755)
    if os.name != "nt":
        return path
    launcher = path.with_name(path.name + ".cmd")
    launcher.write_text(f'@"{sys.executable}" "%~dp0{path.name}" %*\r\n')
    return launcher
