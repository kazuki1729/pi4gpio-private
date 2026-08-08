# Fault-injection testing

## Automated tests

The client tests use a mock socket that disconnects after receiving a request but before returning a response. They verify that the client:

- discards the broken connection and reconnects;
- retries connection attempts only within configured bounds;
- never replays an in-flight request whose execution status is unknown;
- completes the next normal request after reconnection; and
- raises a typed exception when attempts are exhausted.

```bash
python3 -m unittest discover -s clients/python/tests -v
python3 -m unittest discover -s scripts/tests -v
```

## Raspberry Pi systemd test

`scripts/fault_injection_systemd.py` is dry-run by default. It refuses execution while protected production or comparison services are active, does not stop or reconfigure other services, sends no hardware operation, and validates recovery using a deliberately invalid empty JSON request.

Start with the read-only check:

```bash
python3 scripts/fault_injection_systemd.py
```

If `would_execute` is `false`, do not continue. An operator must separately schedule a maintenance window, stop the affected services, and verify the impact. Only after every protected service is inactive may the operator run:

```bash
sudo python3 scripts/fault_injection_systemd.py --execute
```

Pass criteria include a changed daemon PID, an increased restart counter, recreation of the Unix socket, and a successful protocol response after recovery. The script intentionally does not restart Week09; production recovery and queued-data checks remain separate operator actions.
