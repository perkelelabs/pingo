# pingo

Ping a host and see the latency as a bar. Nothing else.

```
$ pingo
█▌
██▎
█▍
█████████████▋

██▊
```

One character per 4 ms. The last character is a partial block (in eighths,
0.5 ms each) showing where in its 4 ms bucket the latency falls:

| latency  | output  | `--ascii` |
|----------|---------|-----------|
| 0-3 ms   | `▏`...`█` | `x`     |
| 4-7 ms   | `█▏`...`██` | `xx`  |
| 8-11 ms  | `██▏`...`███` | `xxx` |
| ...      | ...     | ...       |
| no reply | *(empty line)* | *(empty line)* |

A ping that gets no reply within the interval prints an empty line.

On a terminal the bar is colored by latency: green when fast, fading through
yellow (50 ms) to red (100 ms and up). Color is off when piped or when
`NO_COLOR` is set; force it with `--color` / `--no-color`.

## Usage

```
pingo                 # ping 1.1.1.1 every second
pingo example.com     # any host, IPv4 or IPv6
pingo -i 0.2 8.8.8.8  # custom interval in seconds
pingo --no-color      # no colors
pingo --ascii         # x's instead of block characters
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
