"""Tests the connection to Mesh with a real SSH server and the real program.

Usage: python3 -I service/mesh/test_link.py PATH_OF_GC_COMMANDER

A throwaway SSH server on 127.0.0.1 plays the computer with the Gateway. All
files, keys and policies are made up and are deleted afterwards.
"""

import datetime
import json
import os
import pathlib
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time

here = pathlib.Path(__file__).resolve().parent
commander = pathlib.Path(sys.argv[1]).resolve()
base = pathlib.Path(tempfile.mkdtemp(prefix="gcl-"))
door = base / "door"
running = []
stopping = False


def private(path, text):
    with open(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), "w") as out:
        out.write(text)


def policy(**more):
    ends = datetime.datetime.now(datetime.timezone.utc) + datetime.timedelta(hours=1)
    grant = {"id": "shared", "root": str(base / "shared"), "capabilities": ["list", "read", "search"],
             "expires_at": ends.strftime("%Y-%m-%dT%H:%M:%SZ")}
    private(base / "policy.new", json.dumps({"schema": 1, "device_label": "Test", "grants": [grant], **more}))
    os.replace(base / "policy.new", base / "policy.json")


def until(what, check, seconds=20):
    end = time.time() + seconds
    while not check():
        assert time.time() < end, what
        time.sleep(0.05)


def processes():
    for entry in pathlib.Path("/proc").iterdir():
        if entry.name.isdigit():
            try:
                yield int(entry.name), (entry / "status").read_text(), (entry / "cmdline").read_bytes().split(b"\0")
            except OSError:
                pass


def family(top):
    parents = {pid: int(re.search(r"^PPid:\s+(\d+)", status, re.M)[1]) for pid, status, _ in processes()}
    found = [top]
    for pid in found:
        found += [child for child, parent in parents.items() if parent == pid]
    return found


def signal_all(pids, what):
    for pid in pids:
        try:
            os.kill(pid, what)
        except ProcessLookupError:
            pass


def waiting(at=door):
    """How many scripts are waiting behind this door."""
    return sum(words[-3:-1] == [b"wait", str(at).encode()] and b"python" in words[0] for _, _, words in processes())


class Session:
    """Speaks to Commander the way the Gateway does."""

    def __init__(self, at=door, grant="shared"):
        self.grant = {"grant": grant} if grant else {}
        self.p = subprocess.Popen([sys.executable, "-I", here / "door.py", "enter", at],
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

    def ask(self, tool, **arguments):
        answer = self.raw(tool, **arguments)
        return answer["result"] if answer else None

    def raw(self, tool, **arguments):
        meta = {"io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientCapabilities": {},
                "io.modelcontextprotocol/clientInfo": {"name": "link test", "version": "1"}}
        request = {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                   "params": {"name": tool, "arguments": {**self.grant, **arguments}, "_meta": meta}}
        try:
            self.p.stdin.write(json.dumps(request) + "\n")
            self.p.stdin.flush()
        except BrokenPipeError:
            return None
        line = self.p.stdout.readline()
        return json.loads(line) if line else None

    def close(self):
        try:
            self.p.stdin.close()
        except BrokenPipeError:
            pass
        self.p.wait(10)


def text(result):
    return json.loads(result["content"][0]["text"])


def keep_linked():
    """What the user service does: start again two seconds after it ends."""
    while not stopping:
        command = ["/bin/bash", here / "link.sh", base / "ssh.conf", "gateway", commander,
                   base / "policy.json", base / "receipts.jsonl"]
        p = subprocess.Popen(command, start_new_session=True, stderr=subprocess.DEVNULL)
        running[1:] = [p]
        p.wait()
        time.sleep(2)


def ssh(*words, **options):
    return subprocess.run(["ssh", "-F", base / "ssh.conf", *words], input="", capture_output=True, text=True, **options)


def main():
    global stopping
    (base / "shared").mkdir()
    (base / "shared/hello.txt").write_text("made-up text\n")
    (base / "shared/.env").write_text("HIDDEN-MARKER\n")
    policy()
    for name in ("host", "link"):
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", name, "-f", base / name], check=True)
    with socket.create_server(("127.0.0.1", 0)) as free:
        port = free.getsockname()[1]
    forced = f"exec {sys.executable} -I {here / 'door.py'} wait {door}"
    private(base / "authorized", f'from="127.0.0.1",restrict,command="{forced}" ' + (base / "link.pub").read_text())
    private(base / "sshd.conf", f"""Port {port}
ListenAddress 127.0.0.1
HostKey {base}/host
AuthorizedKeysFile {base}/authorized
PidFile none
PasswordAuthentication no
KbdInteractiveAuthentication no
UsePAM no
StrictModes no
""")
    private(base / "known", f"gateway {(base / 'host.pub').read_text()}")
    private(base / "ssh.conf", f"""Host gateway
  HostName 127.0.0.1
  Port {port}
  IdentityFile {base}/link
  IdentitiesOnly yes
  IdentityAgent none
  HostKeyAlias gateway
  UserKnownHostsFile {base}/known
  GlobalKnownHostsFile /dev/null
  StrictHostKeyChecking yes
  UpdateHostKeys no
  BatchMode yes
  ConnectTimeout 10
  ServerAliveInterval 5
  ServerAliveCountMax 2
  LogLevel ERROR
""")
    running.append(subprocess.Popen(["/usr/sbin/sshd", "-D", "-e", "-f", base / "sshd.conf"], stderr=subprocess.DEVNULL))

    def listening():
        with socket.socket() as probe:
            return probe.connect_ex(("127.0.0.1", port)) == 0
    until("the SSH server starts", listening)

    # The key can only wait behind the door, whatever it asks for.
    for words in (["gateway", "echo reached"], ["-tt", "gateway", "bash"], ["-s", "gateway", "sftp"]):
        try:
            assert ssh(*words, timeout=3).stdout == ""
        except subprocess.TimeoutExpired as late:
            assert not late.stdout, late
    refused = ssh("-o", "ExitOnForwardFailure=yes", "-R", "127.0.0.1:0:127.0.0.1:22", "gateway", timeout=10)
    assert refused.returncode == 255 and "forwarding" in refused.stderr.lower(), refused
    print("ok: the key opens nothing else")

    threading.Thread(target=keep_linked, daemon=True).start()
    until("the door opens", lambda: door.exists() and waiting() == 1)
    assert door.stat().st_mode & 0o077 == 0
    session = Session()
    assert text(session.ask("read_file", path="hello.txt"))["text"] == "made-up text\n"
    for tool, arguments in (("read_file", {"path": ".env"}), ("read_file", {"path": "../policy.json"}),
                            ("write_file", {"path": "x", "text": "x"}), ("create_folder", {"path": "x"}),
                            ("start_command", {"program": "bash"}), ("remove_item", {"path": "hello.txt"})):
        answer = session.ask(tool, **arguments)
        assert answer["isError"] and "HIDDEN-MARKER" not in str(answer), (tool, answer)
    assert sorted(p.name for p in (base / "shared").iterdir()) == [".env", "hello.txt"]
    print("ok: it reads, and changes nothing")
    policy(disabled=True)
    assert session.ask("read_file", path="hello.txt")["isError"]
    policy()
    assert not session.ask("read_file", path="hello.txt")["isError"]
    print("ok: the emergency stop works at once")
    assert Session().ask("read_file", path="hello.txt") is None
    print("ok: only one session at a time")
    session.close()

    until("the door opens again", lambda: door.exists() and waiting() == 1)
    session = Session()
    assert session.ask("read_file", path="hello.txt")
    asleep = family(running[1].pid)
    signal_all(asleep, signal.SIGSTOP)
    began = time.time()
    assert session.ask("read_file", path="hello.txt") is None
    assert 15 < time.time() - began < 30
    signal_all(asleep, signal.SIGCONT)
    until("the door opens after waking", lambda: door.exists() and waiting() == 1, 40)
    session = Session()
    assert session.ask("read_file", path="hello.txt")
    session.close()
    print("ok: a sleeping computer is noticed, and it comes back by itself")

    time.sleep(3)
    until("the door opens once more", lambda: door.exists() and waiting() == 1)
    stopping = True
    signal_all(family(running[1].pid)[::-1], signal.SIGKILL)
    until("nothing is left waiting", lambda: not door.exists() and waiting() == 0)
    print("ok: nothing is left behind when the connection ends")



def changes():
    """An AI asks behind one door. Only the owner's signature, behind the other, makes it happen."""
    doors = base / "doors"
    doors.mkdir(mode=0o700)
    subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "changes", "-f", base / "changes"], check=True)
    with open(base / "authorized", "a") as out:
        out.write(f'from="127.0.0.1",restrict,command="exec {here / "doors.sh"} {doors}" ' + (base / "changes.pub").read_text())
    config = (base / "ssh.conf").read_text().replace(f"{base}/link", f"{base}/changes")
    private(base / "changes.conf", config)
    for words in ([], ["bash"], ["ask;id"], ["ask decide"], ["../home"], ["-s", "sftp"]):
        flags, rest = (["-s"], words[1:]) if words[:1] == ["-s"] else ([], words)
        answer = subprocess.run(["ssh", "-F", base / "changes.conf", *flags, "gateway", *rest], input="", capture_output=True, text=True, timeout=10)
        assert answer.returncode and not answer.stdout, (words, answer)
    print("ok: the key for changes opens two doors and nothing else")

    openssl = lambda *words, data=b"": subprocess.run(["openssl", *words], input=data, capture_output=True, check=True).stdout
    openssl("genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256", "-out", str(base / "phone"))
    ends = datetime.datetime.now(datetime.timezone.utc) + datetime.timedelta(hours=1)
    grant = {"id": "shared", "root": str(base / "shared"), "capabilities": ["list", "read", "write"], "expires_at": ends.strftime("%Y-%m-%dT%H:%M:%SZ")}
    private(base / "changes.json", json.dumps({"schema": 1, "device_label": "Test", "grants": [grant],
            "approvers": [{"name": "phone", "key": openssl("pkey", "-in", str(base / "phone"), "-pubout", "-outform", "DER").hex()}]}))
    for name in ("ask", "decide"):
        running.append(subprocess.Popen(["/bin/bash", here / "link.sh", base / "changes.conf", "gateway", commander, base / "changes.json",
                                         base / "changes.jsonl", base / "undo", name], start_new_session=True, stderr=subprocess.DEVNULL))
    for name in ("ask", "decide"):
        until(f"the {name} door opens", lambda: waiting(doors / f"{name}.sock") == 1 and (doors / f"{name}.sock").exists())
    ask, decide = Session(doors / "ask.sock"), Session(doors / "decide.sock", None)
    asked = text(ask.ask("write_file", path="new.txt", text="hello\n"))
    assert asked["state"] == "proposed" and not (base / "shared/new.txt").exists(), asked
    for tool in ("list_proposals", "read_proposal", "decide_proposal"):
        assert ask.raw(tool, change=asked["change"])["error"]["message"] == "Unknown tool", tool
    assert decide.raw("write_file", path="x", text="x")["error"]["message"] == "Unknown tool"
    print("ok: a change that is asked for waits, and neither side can use the other's tools")
    assert [p["change"] for p in text(decide.ask("list_proposals"))["proposals"]] == [asked["change"]]
    statement = text(decide.ask("read_proposal", change=asked["change"]))["statement"]
    lapses = (datetime.datetime.now(datetime.timezone.utc) + datetime.timedelta(minutes=2)).strftime("%Y-%m-%dT%H:%M:%SZ")
    signature = lambda decision: openssl("dgst", "-sha256", "-sign", str(base / "phone"), data=f"{statement}decision: {decision}\nuntil: {lapses}\n".encode()).hex()
    wrong = decide.ask("decide_proposal", change=asked["change"], decision="apply", until=lapses, signature=signature("discard"))
    assert wrong["isError"] and not (base / "shared/new.txt").exists(), wrong
    good = decide.ask("decide_proposal", change=asked["change"], decision="apply", until=lapses, signature=signature("apply"))
    assert not good["isError"] and (base / "shared/new.txt").read_text() == "hello\n", good
    print("ok: only a signature for this change and this answer makes it happen")


try:
    main()
    stopping = False
    changes()
    print("ALL LINK TESTS PASSED")
finally:
    stopping = True
    for p in running:
        signal_all(family(p.pid)[::-1], signal.SIGKILL)
    shutil.rmtree(base)
