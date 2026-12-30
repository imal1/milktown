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
    services=Path(tmp)/"services"
    subprocess.run(["xcrun","clang","-arch","arm64","-mmacosx-version-min=12.0","-fobjc-arc",
                    "-bundle","-framework","AppKit","-framework","Contacts","-framework","ContactsUI",
                    project/"tools/test_appkit.m",project/"tools/test_startup.m","-o",Path(tmp)/"AppKitFixture.bundle"],check=True)
    startup=Path(tmp)/"startup"
    (startup/"Recovery").mkdir(parents=True)
    draft=startup/"Draft.md"
    draft.write_text("Original on disk")
    (startup/"URL.md").write_text("Opened locally")
    info=draft.stat()
    recovery={"text":"Latest draft","caret":3,"path":str(draft.resolve()),"stamp":{
        "inode":info.st_ino,"second":info.st_mtime_ns//10**9,"nano":info.st_mtime_ns%10**9,"len":info.st_size}}
    (startup/"Recovery/saved.json").write_text(json.dumps(recovery))
    (startup/"Preferences.json").write_text(json.dumps({"locale":"English","autoUpdate":"false","online":"false",
        "autoSave":"false","recovery":"true","recent":"true","quitLast":"false"}))
    subprocess.run(["/usr/bin/sandbox-exec","-f",project/"tools/offline.sb",bin,draft,draft],cwd=tmp,
                   env={**env,"MILKTOWN_TEST_STARTUP":"1","MILKTOWN_HOME":str(startup)},
                   timeout=35,check=True)
    launch_checks=json.loads((startup/"checks.json").read_text())
    if len(launch_checks)!=9 or draft.read_text()!="Original on disk":
        raise SystemExit("Application callbacks lost or saved a disposable draft")
    subprocess.run(["/usr/bin/sandbox-exec","-f",project/"tools/offline.sb",bin],cwd=tmp,
                   env={**env,"MILKTOWN_TEST_SERVICES":"1","MILKTOWN_HOME":str(services)},
                   timeout=35,check=True)
    extra=json.loads((services/"services.json").read_text())
    if not extra:raise SystemExit("No isolated service checks")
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
          '"Subscript"="@~\uf70d"; "Heading 1"="@1"; '
          '"Quote"="@\\U000d"; "Link Reference"="@\\U0009"; '
          '"Footnote"="@\\U0008"; "Horizontal Line"="@\\U001b"; '
          '"Table of Contents"="@ "; "YAML Front Matter"="@\uf728"; '
          '"Underline"="@\uf729"; "Code"="@\uf72b"; '
          '"Inline Math"="@\uf72c"; "Highlight"="@\uf72d"; '
          '"Comment"="a";}')
    subprocess.run(["/usr/bin/sandbox-exec","-f",project/"tools/offline.sb",bin,
                    "-NSUserKeyEquivalents",keys],
                   cwd=tmp,env=env,timeout=35,check=True)
    result=home/"lifecycle.json"
    if not result.exists() or len(json.loads(result.read_text()))<12:
        raise SystemExit("App exited before finishing its lifecycle checks")
    (folder/"lifecycle.json").write_text(json.dumps(json.loads(result.read_text())+extra+launch_checks,indent=2))

