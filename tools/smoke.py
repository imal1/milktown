#!/usr/bin/env python3
"""Start only our own signed executable, in an isolated data directory, then stop it."""
from pathlib import Path
import errno,json,os,shutil,socket,subprocess,sys,tempfile,time
project=Path(__file__).resolve().parents[1]
folder=Path(os.getenv('BB_THREAD_STORAGE',project/'target'/'checks'))
folder.mkdir(exist_ok=True,parents=True)
exe=project/'dist'/'Milktown 2.app'/'Contents'/'MacOS'/'milktown2'
isolated=['/usr/bin/sandbox-exec','-f',str(project/'tools'/'offline.sb')]
# Verify the profile against our own loopback listener. This also distinguishes
# a denied connection from a closed port or an absent Internet connection.
with socket.socket() as listener:
    listener.bind(('127.0.0.1',0))
    listener.listen(1)
    test='import socket,sys;print(socket.socket().connect_ex(("127.0.0.1",int(sys.argv[1]))))'
    error=int(subprocess.check_output([*isolated,sys.executable,'-c',test,str(listener.getsockname()[1])]))
    denied=error in (errno.EPERM,errno.EACCES)
    if not denied:raise SystemExit('Sandbox did not deny IP connections')
with tempfile.TemporaryDirectory(prefix='milktown-test-') as tmp:
    home=Path(tmp)
    doc=home/'Test.md'
    shutil.copyfile(project/'fixtures'/'special.md',doc)
    (home/'Preferences.json').write_text(json.dumps({'locale':'简体中文','online':'false','recent':'true','toolbar':'true'}))
    env={**os.environ,'MILKTOWN_HOME':str(home),'RUST_BACKTRACE':'1','MILKTOWN_TRACE':'1'}
    env.pop('MILKTOWN_RESOURCES',None)
    with (folder/'startup.log').open('w') as log:
        p=subprocess.Popen([*isolated,exe,doc],cwd=home,env=env,stdout=log,stderr=log)
        try:
            deadline=time.monotonic()+16
            initialized=False
            logs=''
            while p.poll() is None and time.monotonic()<deadline:
                time.sleep(0.2)
                logs=(folder/'startup.log').read_text(errors='replace')
                if (home/"Recent.json").is_file() and ('Loading mermaid.js' in logs and 'Loading math/tex-svg.js' in logs):
                    initialized=True
                    time.sleep(1.4)
                    break
            logs=(folder/'startup.log').read_text(errors='replace')
            report={'outboundIPDenied':denied,'documentLoaded':(home/'Recent.json').is_file(),
                    'active':p.poll() is None,
                    'bundledRendererLoaded':initialized,
                    'sourceIntact':doc.read_bytes()==(project/'fixtures'/'special.md').read_bytes(),
                    'noPanic':all(msg not in logs for msg in ['panicked at','Invalid key','Offline asset not found','uncaught exception'])}
        finally:
            if p.poll() is None:
                p.terminate()
                try:p.wait(timeout=4)
                except subprocess.TimeoutExpired:
                    p.kill();p.wait()
    (folder/'startup.json').write_text(json.dumps(report,indent=2))
    if not all(report.values()):
        raise SystemExit("Startup checks failed: "+str(report))
    print('Launched production app with isolated document and bundled renderer')

