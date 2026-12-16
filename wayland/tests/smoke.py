#!/usr/bin/env python3
"""Exercise real Wayland clients with an isolated headless compositor.
The inherited socketpair also works in sandboxes that prohibit listening
on AF_UNIX sockets. Virtual input globals are enabled only for this test."""
from pathlib import Path
import os, socket, subprocess, tempfile, time

root=Path(__file__).resolve().parent.parent
wm=root/"../target/release/wanythingwm"
client=root/"target/wanythingwm-smoke/client"
assert wm.is_file() and client.is_file(), "Build release and run tests/build-client.sh first"
with tempfile.TemporaryDirectory(prefix="wanythingwm-test-") as tmp:
    runtime=Path(tmp)
    config=runtime/"config"/"anythingwm"
    config.mkdir(parents=True)
    marker=runtime/"region-launched"
    # Region chooser prints a simple command, like fuzzel --dmenu.
    (config/"wayland.conf").write_text(f"region_launcher = printf 'touch {marker}\\n'\n")
    env=dict(os.environ,ANYTHINGWM_LOCK="1",ANYTHINGWM_CAPTURE="1",XDG_RUNTIME_DIR=tmp,XDG_CONFIG_HOME=str(config.parent),WLR_HEADLESS_OUTPUTS="1",XKB_DEFAULT_LAYOUT="us")
    server_fd,client_fd=socket.socketpair()
    with open(runtime/"server.log","w+") as log:
        server=subprocess.Popen([wm,"--headless","--test-fd",str(server_fd.fileno())],env=env,pass_fds=(server_fd.fileno(),),stdout=log,stderr=log)
        server_fd.close()
        try:
            result=subprocess.run([client,str(marker)],env=dict(env,WAYLAND_SOCKET=str(client_fd.fileno())),pass_fds=(client_fd.fileno(),),timeout=40)
            client_fd.close()
            assert result.returncode==0
            assert server.poll() is None,"Compositor died"
            assert Path(f"/proc/{server.pid}/comm").read_text().strip()=="anythingWM"
            time.sleep(0.5)  # allow the one-shot post-unmap reclamation to finish
            with open(f"/proc/{server.pid}/smaps_rollup") as f:
                for line in f:
                    if line.startswith(("Rss:","Pss:","Pss_Anon:","Pss_File:","Pss_Shmem:")):print(line.rstrip())
            def cpu_ticks():
                fields=Path(f"/proc/{server.pid}/stat").read_text().rsplit(")",1)[1].split()
                return int(fields[11])+int(fields[12])
            before=cpu_ticks();time.sleep(2)
            print("Idle CPU ticks over 2s:",cpu_ticks()-before)
            server.terminate()
            assert server.wait(timeout=5)==0,"Compositor did not cleanly shut down"
        finally:
            client_fd.close()
            if server.poll() is None:server.kill();server.wait()
            log.seek(0)
            trace=log.read();print(trace);assert "uninitialized xdg_surface" not in trace
