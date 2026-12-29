#!/usr/bin/env python3
"""Verify the real AppKit lifecycle using just this test's own process and files."""
from pathlib import Path
import json
import os
import subprocess
import tempfile

project=Path(__file__).resolve().parents[1]
folder=Path(os.getenv("BB_THREAD_STORAGE",project/"target"/"checks"))
folder.mkdir(exist_ok=True,parents=True)
bin=project/"target"/"aarch64-apple-darwin"/"debug"/"examples"/"lifecycle"
resources=project/"dist"/"Milktown.app"/"Contents"/"Resources"
if (resources/"offscreen.js").read_bytes() != (project/"assets/offscreen.js").read_bytes():
    raise SystemExit("Run scripts/build.sh to update the packaged offscreen renderer before testing print sheets.")
with tempfile.TemporaryDirectory(prefix="milktown-gpui-") as tmp:
    home=Path(tmp)/"test"
    env={**os.environ,"MILKTOWN_HOME":str(home),"MILKTOWN_RESOURCES":str(resources),
         "MILKTOWN_TEST_CLIPBOARD":"isolated","RUST_BACKTRACE":"1"}
    subprocess.run(["/usr/bin/sandbox-exec","-f",project/"tools/offline.sb",bin],
                   cwd=tmp,env=env,timeout=35,check=True)
    (folder/"menus.json").write_bytes((home/"menus.json").read_bytes())
    for item in ("lifecycle.json","Session.json"):
        if not (home/item).exists():raise SystemExit("Missing session output "+item)
    env["MILKTOWN_TEST_RELAUNCH"]="1"
    # Argument-domain overrides live only in this process. Never write defaults.
    # NSUpArrowFunctionKey through NSRightArrowFunctionKey, and NSF10FunctionKey.
    keys=('{"Heading 2"="@~j"; "Superscript"="@~y"; '
          '"Heading 3"="@~\uf700"; "Heading 4"="@~\uf701"; '
          '"Heading 5"="@~\uf702"; "Heading 6"="@~\uf703"; '
          '"Subscript"="@~\uf70d";}')
    subprocess.run(["/usr/bin/sandbox-exec","-f",project/"tools/offline.sb",bin,
                    "-NSUserKeyEquivalents",keys],
                   cwd=tmp,env=env,timeout=35,check=True)
    result=home/"lifecycle.json"
    if not result.exists() or len(json.loads(result.read_text()))<12:
        raise SystemExit("App exited before finishing its lifecycle checks")
    (folder/"lifecycle.json").write_bytes(result.read_bytes())

