#!/usr/bin/env python3
"""Build and deploy the Discord 2017 web UI (https://discord.fluxless.net) to the VPS.

Uploads the compiled Go static `webserver` binary and a gzipped `ui-dist` bundle
over SFTP, swaps into place, and restarts the `discord2017-web` user systemd unit.

Credentials: VPS_PASSWORD env var, or interactive prompt (never hardcoded).
Usage:
  python deploy/update_web.py --host 15.204.100.118 --user team
  python deploy/update_web.py --api-origin https://chat.fluxless.net
"""
import argparse
import getpass
import os
import pathlib
import shutil
import subprocess
import tarfile
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parents[1]
SERVICES = ROOT / "services"


def find_go() -> str:
    g = shutil.which("go")
    if g:
        return g
    cand = pathlib.Path(r"C:\Program Files\Go\bin\go.exe")
    if cand.exists():
        return str(cand)
    raise SystemExit("Go toolchain not found.")


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--host", default=os.environ.get("VPS_HOST", "15.204.100.118"))
    ap.add_argument("--user", default=os.environ.get("VPS_USER", "team"))
    ap.add_argument("--api-origin", default=os.environ.get("DS2017_DEFAULT_SERVER", "https://chat.fluxless.net"),
                    help="Backend REST origin baked into the web bundle's defaultServer")
    args = ap.parse_args()

    print(f"Building ui-dist with defaultServer={args.api_origin} ...")
    subprocess.run(
        ["node", str(ROOT / "scripts" / "build-ui.mjs"), "--out", str(ROOT / "ui-dist"), "--default-server", args.api_origin],
        cwd=str(ROOT), check=True,
    )

    web_bin = SERVICES / "bin" / "discord2017-web-linux-amd64"
    env = dict(os.environ, GOOS="linux", GOARCH="amd64", CGO_ENABLED="0")
    subprocess.run(
        [find_go(), "build", "-trimpath", "-ldflags=-s -w", "-o", str(web_bin), "./cmd/webserver"],
        cwd=str(SERVICES), env=env, check=True,
    )

    tgz_path = pathlib.Path(tempfile.gettempdir()) / "ds2017-ui-dist.tar.gz"
    with tarfile.open(tgz_path, "w:gz") as tf:
        for item in sorted((ROOT / "ui-dist").rglob("*")):
            tf.add(item, arcname=str(item.relative_to(ROOT / "ui-dist")), recursive=False)
    print(f"Packed {tgz_path} ({tgz_path.stat().st_size / 1048576:.1f} MB)")

    import paramiko
    password = os.environ.get("VPS_PASSWORD") or getpass.getpass(f"SSH password for {args.user}@{args.host}: ")
    ssh = paramiko.SSHClient()
    ssh.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    ssh.connect(args.host, username=args.user, password=password, timeout=20)

    remote_root = f"/home/{args.user}/discord2017"
    unit_path = f"/home/{args.user}/.config/systemd/user/discord2017-web.service"

    sftp = ssh.open_sftp()
    sftp.put(str(web_bin), f"{remote_root}/bin/webserver.new")
    sftp.chmod(f"{remote_root}/bin/webserver.new", 0o755)
    sftp.put(str(tgz_path), "/tmp/ds2017-ui-dist.tar.gz")

    unit = f"""[Unit]
Description=Discord 2017 Web UI Static Server (127.0.0.1:18099)

[Service]
Type=simple
WorkingDirectory=%h/discord2017
ExecStart=%h/discord2017/bin/webserver -addr 127.0.0.1:18099 -dir %h/discord2017/ui-dist
UMask=0077
NoNewPrivileges=yes
Restart=always
RestartSec=3
TimeoutStopSec=10

[Install]
WantedBy=default.target
"""
    with sftp.open(unit_path, "w") as f:
        f.write(unit)
    sftp.chmod(unit_path, 0o644)
    sftp.close()

    cmd = (
        "set -e\n"
        f"mv {remote_root}/bin/webserver.new {remote_root}/bin/webserver\n"
        f"rm -rf {remote_root}/ui-dist.new && mkdir -p {remote_root}/ui-dist.new\n"
        f"tar -xzf /tmp/ds2017-ui-dist.tar.gz -C {remote_root}/ui-dist.new\n"
        "rm -f /tmp/ds2017-ui-dist.tar.gz\n"
        "systemctl --user daemon-reload\n"
        "systemctl --user enable discord2017-web\n"
        "systemctl --user stop discord2017-web || true\n"
        f"if [ -d {remote_root}/ui-dist ]; then mv {remote_root}/ui-dist {remote_root}/ui-dist.old; fi\n"
        f"mv {remote_root}/ui-dist.new {remote_root}/ui-dist\n"
        "systemctl --user start discord2017-web\n"
        "sleep 1\n"
        f"rm -rf {remote_root}/ui-dist.old || true\n"
        "systemctl --user is-active discord2017-web\n"
        "curl -sS http://127.0.0.1:18099/healthz && echo\n"
    )
    _, so, se = ssh.exec_command(cmd, timeout=120)
    print(so.read().decode(errors="replace"), se.read().decode(errors="replace"))
    ssh.close()


if __name__ == "__main__":
    main()
