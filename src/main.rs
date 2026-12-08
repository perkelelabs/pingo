//! pingo: ping a host and print latency as a bar.
//!
//! One character per 4 ms bucket: 0-3 ms -> 1 char, 4-7 ms -> 2, 8-11 ms -> 3, ...
//! The last character is a partial block (eighths) showing where in its bucket
//! the latency falls, e.g. 5 ms -> `█▍`. `--ascii` prints plain `x`s instead.
//! A lost / timed out ping prints an empty line.
//! On a terminal the bar is colored from green (fast) through yellow to red (>= 100 ms).
//!
//! Uses unprivileged ICMP datagram sockets (net.ipv4.ping_group_range), no root needed.

use std::io::{self, Write};
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::time::{Duration, Instant};
use std::{env, mem, process, thread};

const BUCKET_MS: f64 = 4.0;
const EIGHTHS: [char; 8] = ['▏', '▎', '▍', '▌', '▋', '▊', '▉', '█'];

/// Pure mapping from latency to bar.
fn bar(ms: Option<f64>, ascii: bool) -> String {
    let Some(ms) = ms else { return String::new() };
    let ms = ms.max(0.0);
    let full = (ms / BUCKET_MS) as usize;
    if ascii {
        return "x".repeat(full + 1);
    }
    let rem = ms - full as f64 * BUCKET_MS; // [0, BUCKET_MS)
    let eighth = ((rem / BUCKET_MS * 8.0) as usize).min(7);
    let mut s = "█".repeat(full);
    s.push(EIGHTHS[eighth]);
    s
}

/// Latency at which the color is fully red.
const RED_MS: f64 = 100.0;

/// Pure mapping from latency to RGB: green (0 ms) -> yellow -> red (>= RED_MS).
fn color(ms: f64) -> (u8, u8, u8) {
    let t = (ms / RED_MS).clamp(0.0, 1.0);
    if t < 0.5 {
        ((t * 2.0 * 255.0).round() as u8, 255, 0)
    } else {
        (255, ((1.0 - (t - 0.5) * 2.0) * 255.0).round() as u8, 0)
    }
}

fn colorize(s: &str, ms: f64) -> String {
    let (r, g, b) = color(ms);
    format!("\x1b[38;2;{r};{g};{b}m{s}\x1b[0m")
}

struct Pinger {
    fd: libc::c_int,
    addr: SocketAddr,
}

impl Pinger {
    fn new(addr: SocketAddr) -> io::Result<Self> {
        let (domain, proto) = match addr {
            SocketAddr::V4(_) => (libc::AF_INET, libc::IPPROTO_ICMP),
            SocketAddr::V6(_) => (libc::AF_INET6, libc::IPPROTO_ICMPV6),
        };
        let fd = unsafe { libc::socket(domain, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, proto) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { fd, addr })
    }

    fn send(&self, seq: u16) -> io::Result<()> {
        let typ = if self.addr.is_ipv4() { 8 } else { 128 };
        let mut pkt = [0u8; 24];
        pkt[0] = typ;
        // id is overwritten by the kernel for ping sockets; checksum is computed by the kernel.
        pkt[6..8].copy_from_slice(&seq.to_be_bytes());
        pkt[8..].copy_from_slice(b"pingo-pingo-pong");

        let r = unsafe {
            match self.addr {
                SocketAddr::V4(a) => {
                    let mut sa: libc::sockaddr_in = mem::zeroed();
                    sa.sin_family = libc::AF_INET as _;
                    sa.sin_addr.s_addr = u32::from_ne_bytes(a.ip().octets());
                    libc::sendto(
                        self.fd,
                        pkt.as_ptr() as *const _,
                        pkt.len(),
                        0,
                        &sa as *const _ as *const libc::sockaddr,
                        mem::size_of::<libc::sockaddr_in>() as _,
                    )
                }
                SocketAddr::V6(a) => {
                    let mut sa: libc::sockaddr_in6 = mem::zeroed();
                    sa.sin6_family = libc::AF_INET6 as _;
                    sa.sin6_addr.s6_addr = a.ip().octets();
                    sa.sin6_scope_id = a.scope_id();
                    libc::sendto(
                        self.fd,
                        pkt.as_ptr() as *const _,
                        pkt.len(),
                        0,
                        &sa as *const _ as *const libc::sockaddr,
                        mem::size_of::<libc::sockaddr_in6>() as _,
                    )
                }
            }
        };
        if r < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    /// Wait until `deadline` for an echo reply with `seq`. Returns true if received.
    fn wait_reply(&self, seq: u16, deadline: Instant) -> bool {
        let reply_type = if self.addr.is_ipv4() { 0 } else { 129 };
        let mut buf = [0u8; 1500];
        loop {
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            let ms = (deadline - now).as_millis().clamp(1, i32::MAX as u128) as i32;
            let mut pfd = libc::pollfd { fd: self.fd, events: libc::POLLIN, revents: 0 };
            let n = unsafe { libc::poll(&mut pfd, 1, ms) };
            if n <= 0 {
                continue;
            }
            let len = unsafe {
                libc::recv(self.fd, buf.as_mut_ptr() as *mut _, buf.len(), libc::MSG_DONTWAIT)
            };
            if len < 8 {
                continue;
            }
            if buf[0] == reply_type && u16::from_be_bytes([buf[6], buf[7]]) == seq {
                return true;
            }
        }
    }
}

impl Drop for Pinger {
    fn drop(&mut self) {
        unsafe { libc::close(self.fd) };
    }
}

fn usage() -> ! {
    eprintln!("usage: pingo [-i seconds] [--color|--no-color] [--ascii] [host]");
    eprintln!("  default host 1.1.1.1, interval 1s, color when stdout is a terminal");
    process::exit(2);
}

fn resolve(host: &str) -> Option<SocketAddr> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Some(SocketAddr::new(ip, 0));
    }
    let addrs: Vec<SocketAddr> = (host, 0).to_socket_addrs().ok()?.collect();
    addrs.iter().find(|a| a.is_ipv4()).or(addrs.first()).copied()
}

fn main() {
    let mut host = String::from("1.1.1.1");
    let mut interval = Duration::from_secs(1);
    let mut color_mode: Option<bool> = None;
    let mut ascii = false;
    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-i" => {
                let s: f64 = args.next().and_then(|v| v.parse().ok()).unwrap_or_else(|| usage());
                if !(s > 0.0) {
                    usage();
                }
                interval = Duration::from_secs_f64(s);
            }
            "--color" => color_mode = Some(true),
            "--no-color" => color_mode = Some(false),
            "--ascii" => ascii = true,
            "-h" | "--help" => usage(),
            _ => host = a,
        }
    }

    let addr = resolve(&host).unwrap_or_else(|| {
        eprintln!("pingo: cannot resolve {host}");
        process::exit(1);
    });
    let pinger = Pinger::new(addr).unwrap_or_else(|e| {
        eprintln!("pingo: socket: {e} (check net.ipv4.ping_group_range)");
        process::exit(1);
    });

    let use_color = match color_mode {
        Some(c) => c,
        None => {
            env::var_os("NO_COLOR").map_or(true, |v| v.is_empty())
                && unsafe { libc::isatty(libc::STDOUT_FILENO) } == 1
        }
    };

    let stdout = io::stdout();
    let mut seq: u16 = 0;
    loop {
        seq = seq.wrapping_add(1);
        let start = Instant::now();
        let deadline = start + interval;
        let rtt = match pinger.send(seq) {
            Ok(()) if pinger.wait_reply(seq, deadline) => {
                Some(start.elapsed().as_secs_f64() * 1000.0)
            }
            _ => None,
        };
        let mut out = stdout.lock();
        let line = match rtt {
            Some(ms) if use_color => colorize(&bar(rtt, ascii), ms),
            _ => bar(rtt, ascii),
        };
        if writeln!(out, "{line}").and_then(|_| out.flush()).is_err() {
            return; // broken pipe
        }
        drop(out);
        let now = Instant::now();
        if now < deadline {
            thread::sleep(deadline - now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{bar, color};

    #[test]
    fn colors() {
        assert_eq!(color(0.0), (0, 255, 0));
        assert_eq!(color(50.0), (255, 255, 0));
        assert_eq!(color(100.0), (255, 0, 0));
        assert_eq!(color(500.0), (255, 0, 0));
        assert_eq!(color(-5.0), (0, 255, 0));
        let (r, g, _) = color(25.0);
        assert!(r > 100 && r < 150 && g == 255);
    }

    #[test]
    fn buckets() {
        let a = |ms| bar(ms, true);
        assert_eq!(a(None), "");
        assert_eq!(a(Some(0.0)), "x");
        assert_eq!(a(Some(3.9)), "x");
        assert_eq!(a(Some(4.0)), "xx");
        assert_eq!(a(Some(7.9)), "xx");
        assert_eq!(a(Some(8.0)), "xxx");
        assert_eq!(a(Some(11.9)), "xxx");
        assert_eq!(a(Some(12.0)), "xxxx");
        assert_eq!(a(Some(-1.0)), "x");
    }

    #[test]
    fn blocks() {
        let b = |ms| bar(Some(ms), false);
        assert_eq!(bar(None, false), "");
        assert_eq!(b(0.0), "▏");
        assert_eq!(b(2.0), "▋");
        assert_eq!(b(3.9), "█");
        assert_eq!(b(4.0), "█▏");
        assert_eq!(b(5.0), "█▍");
        assert_eq!(b(11.9), "███");
        assert_eq!(b(12.0), "███▏");
        for ms in 0..200 {
            let ms = ms as f64 * 0.37;
            assert_eq!(b(ms).chars().count(), bar(Some(ms), true).len());
        }
    }
}
