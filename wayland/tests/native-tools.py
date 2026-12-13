#!/usr/bin/env python3
"""Optional integration check with actual wmenu and swaybg executables."""
import os, socket, subprocess, tempfile, time, select, shutil
from pathlib import Path
root=Path(__file__).resolve().parent.parent
wm=root/"../target/release/wanythingwm"
driver=root/"target/wanythingwm-smoke/client"
for cmd in ("wmenu","swaybg"):
    if not shutil.which(cmd):
        print("Skipping native utility, not installed:",cmd)
        continue
    with tempfile.TemporaryDirectory(prefix="wp-native-") as td:
        env=dict(os.environ,XDG_CONFIG_HOME=td+"/config",XDG_RUNTIME_DIR=td,ANYTHINGWM_DEBUG="1",WLR_HEADLESS_OUTPUTS="1")
        a,b=socket.socketpair()
        i,j=socket.socketpair()
        with open(td+"/server.log","w+") as log:
            server=subprocess.Popen([wm,"--headless","--test-fd",str(a.fileno()),"--test-fd",str(i.fileno())],env=env,pass_fds=(a.fileno(),i.fileno()),stdout=log,stderr=log)
            a.close();i.close()
            procs=[server]
            try:
                keys=subprocess.Popen([driver,"--menu-driver"],env=dict(env,WAYLAND_SOCKET=str(j.fileno())),pass_fds=(j.fileno(),),stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
                procs.append(keys);j.close()
                assert select.select([keys.stdout],[],[],8)[0], "Input driver timed out"
                assert keys.stdout.readline().strip()==b"READY"
                args=[cmd] if cmd=="wmenu" else [cmd,"-c","112233"]
                client=subprocess.Popen(args,env=dict(env,WAYLAND_SOCKET=str(b.fileno())),pass_fds=(b.fileno(),),stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
                procs.append(client);b.close()
                if cmd=="wmenu":
                    client.stdin.write(b"kitty\nfirefox\n");client.stdin.flush();client.stdin.close();client.stdin=None
                for _ in range(30):
                    time.sleep(.1);log.flush();log.seek(0)
                    if "New wlr_surface" in log.read():break
                    assert client.poll() is None,client.stderr.read()
                else:raise AssertionError("No native layer surface")
                time.sleep(.3)
                if cmd=="wmenu":
                    keys.stdin.write(b"\n");keys.stdin.flush()
                    out,err=client.communicate(timeout=8)
                    assert client.returncode==0,(out,err)
                    assert out.strip()==b"kitty",(out,err)
                    print("Actual wmenu: mapped, received Enter, returned selected command")
                else:
                    assert client.poll() is None
                    print("Actual swaybg: layer surface mapped")
                    client.terminate();client.wait(timeout=5)
                keys.stdin.close();keys.stdin=None
                assert keys.wait(timeout=5)==0
                server.terminate();assert server.wait(timeout=5)==0
            finally:
                b.close();j.close()
                for p in reversed(procs):
                    if p.poll() is None:p.kill();p.wait()
                log.seek(0)
                if any(p.returncode not in (0,-15) for p in procs):print(log.read())
