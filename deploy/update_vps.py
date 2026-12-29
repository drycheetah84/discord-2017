#!/usr/bin/env python3
"""Build and deploy the Discord 2017 Go backend to the VPS over SSH.

Never hardcodes credentials. Password resolution order:
  1. VPS_PASSWORD environment variable
  2. Interactive prompt (getpass)

Usage (from repo root on Windows):
  python deploy/update_vps.py --host 15.204.100.118 --user team

Requires: Python paramiko (`pip install paramiko`) and Go installed locally.
"""
import argparse
import getpass
import os
import pathlib
import shutil
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parents[1]
SERVICES = ROOT / "services"
LOCAL_BIN = SERVICES / "bin" / "discord2017-server-linux-amd64"


def find_go() -> str:
    g = shutil.which("go")
    if g:
        return g
    cand = pathlib.Path(r"C:\Program Files\Go\bin\go.exe")
    if cand.exists():
        return str(cand)
    raise SystemExit("Go toolchain not found in PATH.")


def build_linux_binary() -> None:
    env = dict(os.environ, GOOS="linux", GOARCH="amd64", CGO_ENABLED="0")
    LOCAL_BIN.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        [find_go(), "build", "-trimpath", "-ldflags=-s -w", "-o", str(LOCAL_BIN), "./cmd/server"],
        cwd=str(SERVICES), env=env, check=True,
    )
    print(f"Built {LOCAL_BIN} ({LOCAL_BIN.stat().st_size} bytes)")


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--host", default=os.environ.get("VPS_HOST", "15.204.100.118"))
    ap.add_argument("--user", default=os.environ.get("VPS_USER", "team"))
    ap.add_argument("--public-host", default=None, help="Host advertised for direct voice WS (defaults to --host)")
    args = ap.parse_args()

    build_linux_binary()

    try:
        import paramiko
    except ImportError:
        raise SystemExit("paramiko required: pip install paramiko")

    password = os.environ.get("VPS_PASSWORD") or getpass.getpass(f"SSH password for {args.user}@{args.host}: ")
    public_host = args.public_host or args.host

    ssh = paramiko.SSHClient()
    ssh.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    ssh.connect(args.host, username=args.user, password=password, timeout=20)

    def run(cmd: str) -> str:
        _, so, se = ssh.exec_command(cmd, timeout=60)
        out = so.read().decode(errors="replace")
        err = se.read().decode(errors="replace")
        if out or err:
            print(out + err)
        return out

    sftp = ssh.open_sftp()
    remote_dir = f"/home/{args.user}/discord2017"
    for d in [remote_dir, f"{remote_dir}/bin", f"{remote_dir}/data", f"{remote_dir}/backups", f"/home/{args.user}/.config/systemd/user"]:
        try:
            sftp.mkdir(d)
        except IOError:
            pass
    sftp.put(str(LOCAL_BIN), f"{remote_dir}/bin/discord2017-server.new")
    sftp.chmod(f"{remote_dir}/bin/discord2017-server.new", 0o755)

    unit = f"""[Unit]
Description=Discord 2017 Go Backend (Prod Auth)

[Service]
Type=simple
WorkingDirectory=%h/discord2017
ExecStart=%h/discord2017/bin/discord2017-server -http 0.0.0.0:18090 -gateway 0.0.0.0:18091 -voice 0.0.0.0:18092 -voice-udp 18093 -unified 127.0.0.1:18089 -gateway-url auto -data %h/discord2017/data/messages.json
Environment=DISCORD2017_VOICE_ENDPOINT={public_host}:18092
UMask=0077
NoNewPrivileges=yes
Restart=always
RestartSec=3
TimeoutStopSec=15

[Install]
WantedBy=default.target
"""
    with sftp.open(f"/home/{args.user}/.config/systemd/user/discord2017.service", "w") as f:
        f.write(unit)
    sftp.chmod(f"/home/{args.user}/.config/systemd/user/discord2017.service", 0o644)
    sftp.close()

    run(f"cp -n {remote_dir}/data/messages.json {remote_dir}/backups/messages-pre-update-$(date +%s).json 2>/dev/null || true")
    run(f"mv {remote_dir}/bin/discord2017-server.new {remote_dir}/bin/discord2017-server")
    run("systemctl --user daemon-reload && systemctl --user enable discord2017 && systemctl --user restart discord2017")
    time.sleep(2)
    state = run("systemctl --user is-active discord2017").strip()
    print("Service state:", state)
    if state != "active":
        run("journalctl --user -u discord2017 -n 40 --no-pager")
        ssh.close()
        raise SystemExit("discord2017 service failed to become active")
    run("curl -sS http://127.0.0.1:18090/api/v6/gateway && echo")
    ssh.close()


if __name__ == "__main__":
    main()
