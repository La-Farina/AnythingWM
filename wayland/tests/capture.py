"""Verify screencopy opt-in and 125% output scale using a real grim client."""
import os, socket, struct, subprocess, tempfile
from pathlib import Path
wm=Path(__file__).resolve().parents[2]/"target/release/wanythingwm"
for capture in ("0","1"):
    with tempfile.TemporaryDirectory() as td:
        a,b=socket.socketpair()
        env=dict(os.environ,XDG_CONFIG_HOME=td,XDG_RUNTIME_DIR=td,WLR_HEADLESS_OUTPUTS="1",ANYTHINGWM_CAPTURE=capture,ANYTHINGWM_SCALE="1.25",ANYTHINGWM_RESTORE="0")
        server=subprocess.Popen([wm,"--headless","--test-fd",str(a.fileno())],env=env,pass_fds=(a.fileno(),))
        a.close()
        try:
            result=subprocess.run(["grim","-s","1","-"],env=dict(env,WAYLAND_SOCKET=str(b.fileno())),pass_fds=(b.fileno(),),capture_output=True,timeout=10)
            if capture=="0":
                assert result.returncode and b"screencopy" in result.stderr,result.stderr
            else:
                assert result.returncode==0,result.stderr
                assert result.stdout.startswith(b"\x89PNG")
                assert struct.unpack(">II",result.stdout[16:24])==(1024,576),result.stdout[:32]
            print("grim",capture,"passed")
        finally:
            b.close();server.terminate();server.wait(timeout=5)
