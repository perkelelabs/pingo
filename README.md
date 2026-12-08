# pingo

Ping a host and see the latency as a bar of `x`s. Nothing else.

```
$ pingo
xx
xxx
xx
xxxxxxxxxxxxxx

xxx
```

One `x` per 4 ms:

| latency  | output  |
|----------|---------|
| 0-3 ms   | `x`     |
| 4-7 ms   | `xx`    |
| 8-11 ms  | `xxx`   |
| ...      | ...     |
| no reply | *(empty line)* |

A ping that gets no reply within the interval prints an empty line.

## Usage

```
pingo                 # ping 1.1.1.1 every second
pingo example.com     # any host, IPv4 or IPv6
pingo -i 0.2 8.8.8.8  # custom interval in seconds
```

## How it works

Linux only. Uses unprivileged ICMP datagram sockets, so no root or
`setcap` is needed as long as your group is within
`net.ipv4.ping_group_range` (the default on Fedora and most modern distros).
Single dependency: `libc`.

## Build

```
cargo build --release
```

or in Podman, installing to `~/.local/bin/pingo`:

```
./build.sh
```

## License

MIT
