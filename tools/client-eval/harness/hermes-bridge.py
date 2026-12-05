"""Hermes Agent's own wake path for the harness kit (K27, #6078), with no model.

Hermes's interactive CLI runs a background command with notify_on_complete, and while idle drains its process
registry's notifications every 0.1 s; each one becomes the next turn's input (cli.py, process_loop). This bridge does
exactly that with Hermes's own `tools.process_registry`, imported from an installed Hermes, and prints each
notification as one JSON line: {"exit_code", "output"} (output is the tail Hermes hands the agent). The turn itself is
the kit's scripted agent (hermes.mjs). A line "go" on stdin starts the command again, as the agent's last step of its
turn; end of stdin, or SIGTERM, ends it, and Hermes's own kill_all ends the command.

  <hermes python> hermes-bridge.py '<json: {"command": str, "cwd": str, "env": {..}}>'
"""
import json
import queue
import signal
import sys
import threading
import time

from tools.process_registry import process_registry

spec = json.loads(sys.argv[1])
go = queue.Queue()


def read_stdin():
    for line in sys.stdin:
        if line.strip() == "go":
            go.put(True)
    go.put(None)


def stop(*_):
    process_registry.kill_all()
    sys.exit(0)


signal.signal(signal.SIGTERM, stop)
threading.Thread(target=read_stdin, daemon=True).start()

while True:
    session = process_registry.spawn_local(spec["command"], cwd=spec["cwd"], env_vars=spec["env"])
    session.notify_on_complete = True
    print(json.dumps({"started": session.id}), flush=True)
    events = []
    while not events:
        time.sleep(0.1)
        events = process_registry.drain_notifications()
    for event, _text in events:
        print(json.dumps({"exit_code": event.get("exit_code"), "output": event.get("output", "")}), flush=True)
    if go.get() is None:
        stop()
