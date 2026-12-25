//! Embedded RESP2 cache service. It binds loopback only and is intended for local development.
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
    fs::{self, OpenOptions},
    io::{BufReader, Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const MAX_CLIENTS: usize = 64;
const MAX_ARGS: usize = 1024;
const MAX_BULK: usize = 8 * 1024 * 1024;
const MAX_LINE: usize = 64;
const LATENCY_BUCKETS: usize = 8;
const LATENCY_LIMITS_NS: [u128; LATENCY_BUCKETS - 1] = [
    1_000,
    10_000,
    100_000,
    1_000_000,
    10_000_000,
    100_000_000,
    1_000_000_000,
];
const EXPIRY_SCAN_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Default)]
struct Counters {
    commands: u64,
    hits: u64,
    misses: u64,
    errors: u64,
    latency_buckets: [u64; LATENCY_BUCKETS],
    latency_count: u64,
    latency_sum_ns: u64,
}
struct Entry {
    value: Vec<u8>,
    expires: Option<Instant>,
    generation: u64,
}
#[derive(Eq, PartialEq)]
struct ExpiryToken {
    deadline: Instant,
    key: String,
    generation: u64,
}
impl Ord for ExpiryToken {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.deadline
            .cmp(&other.deadline)
            .then_with(|| self.key.cmp(&other.key))
            .then_with(|| self.generation.cmp(&other.generation))
    }
}
impl PartialOrd for ExpiryToken {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
#[derive(Default)]
struct State {
    values: HashMap<String, Entry>,
    expiry_queue: BinaryHeap<Reverse<ExpiryToken>>,
    next_generation: u64,
    bytes: usize,
    counters: Counters,
}
struct Shared {
    state: Mutex<State>,
    max_bytes: usize,
    clients: AtomicUsize,
}

const SNAPSHOT_VERSION: u32 = 1;
#[derive(Serialize, Deserialize)]
struct SnapshotEntry {
    key: String,
    value: Vec<u8>,
    expires_unix_ms: Option<u128>,
}
#[derive(Serialize, Deserialize)]
struct SnapshotPayload {
    version: u32,
    entries: Vec<SnapshotEntry>,
}
#[derive(Serialize, Deserialize)]
struct SnapshotDocument {
    payload: SnapshotPayload,
    checksum: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestoreResult {
    pub restored: usize,
    pub expired: usize,
}
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |diff, (x, y)| diff | (x ^ y)) == 0
}

/// Handle controls one cache listener and joins its accept loop when stopped or dropped.
pub struct ServerHandle {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    cleanup_thread: Option<JoinHandle<()>>,
    shared: Arc<Shared>,
}
/// Low-cardinality operational counters displayed by the desktop cache panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheMetrics {
    pub commands: u64,
    pub hits: u64,
    pub misses: u64,
    pub errors: u64,
    pub keys: usize,
    pub used_bytes: usize,
    pub max_bytes: usize,
    pub clients: usize,
    /// Counts for <=1us, <=10us, <=100us, <=1ms, <=10ms, <=100ms, <=1s, >1s.
    pub latency_buckets: [u64; LATENCY_BUCKETS],
    pub latency_count: u64,
    pub latency_sum_ns: u64,
}
impl ServerHandle {
    /// Returns the bound loopback address.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }
    /// Returns a point-in-time view of counters and current capacity use.
    pub fn metrics(&self) -> CacheMetrics {
        let Ok(s) = self.shared.state.lock() else {
            return CacheMetrics::default();
        };
        CacheMetrics {
            commands: s.counters.commands,
            hits: s.counters.hits,
            misses: s.counters.misses,
            errors: s.counters.errors,
            keys: s.values.len(),
            used_bytes: s.bytes,
            max_bytes: self.shared.max_bytes,
            clients: self.shared.clients.load(Ordering::Relaxed),
            latency_buckets: s.counters.latency_buckets,
            latency_count: s.counters.latency_count,
            latency_sum_ns: s.counters.latency_sum_ns,
        }
    }
    /// Exports live entries. Expiry is recorded as an absolute Unix epoch timestamp
    /// in milliseconds; monotonic `Instant` values are never serialized.
    pub fn export_snapshot(&self, path: impl AsRef<Path>) -> Result<()> {
        let now = Instant::now();
        let wall_now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
        let state = self
            .shared
            .state
            .lock()
            .map_err(|_| anyhow::anyhow!("cache state poisoned"))?;
        let mut entries: Vec<SnapshotEntry> = state
            .values
            .iter()
            .filter_map(|(key, entry)| {
                if entry.expires.is_some_and(|deadline| deadline <= now) {
                    return None;
                }
                let expires_unix_ms = entry.expires.map(|deadline| {
                    wall_now.saturating_add(deadline.saturating_duration_since(now).as_millis())
                });
                Some(SnapshotEntry {
                    key: key.clone(),
                    value: entry.value.clone(),
                    expires_unix_ms,
                })
            })
            .collect();
        entries.sort_by(|a, b| a.key.cmp(&b.key));
        let payload = SnapshotPayload {
            version: SNAPSHOT_VERSION,
            entries,
        };
        let checksum = format!("{:x}", Sha256::digest(serde_json::to_vec(&payload)?));
        let bytes = serde_json::to_vec(&SnapshotDocument { payload, checksum })?;
        let path = path.as_ref();
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let name = path
            .file_name()
            .context("snapshot path has no filename")?
            .to_string_lossy();
        let tmp = parent.join(format!(".{name}.{}.tmp", std::process::id()));
        let result = (|| -> Result<()> {
            let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            fs::rename(&tmp, path)?;
            if let Ok(dir) = OpenOptions::new().read(true).open(parent) {
                let _ = dir.sync_all();
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }

    /// Imports into an empty cache; expired entries are skipped and counted.
    pub fn import_snapshot(&self, path: impl AsRef<Path>) -> Result<RestoreResult> {
        let max_file = self
            .shared
            .max_bytes
            .saturating_mul(8)
            .saturating_add(1_048_576);
        let mut file = OpenOptions::new().read(true).open(path)?;
        let mut bytes = Vec::new();
        std::io::Read::by_ref(&mut file)
            .take(max_file.saturating_add(1) as u64)
            .read_to_end(&mut bytes)?;
        if bytes.len() > max_file {
            bail!("snapshot exceeds size limit");
        }
        let doc: SnapshotDocument =
            serde_json::from_slice(&bytes).context("invalid snapshot JSON")?;
        if doc.payload.version != SNAPSHOT_VERSION {
            bail!("unsupported snapshot version {}", doc.payload.version);
        }
        let expected = format!("{:x}", Sha256::digest(serde_json::to_vec(&doc.payload)?));
        if !constant_time_eq(doc.checksum.as_bytes(), expected.as_bytes()) {
            bail!("snapshot checksum mismatch");
        }
        let wall_now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
        let mono_now = Instant::now();
        let mut values = HashMap::new();
        let mut expiry_queue = BinaryHeap::new();
        let mut total = 0usize;
        let mut expired = 0usize;
        for item in doc.payload.entries {
            if item.key.is_empty() {
                bail!("snapshot contains an empty key");
            }
            if item.expires_unix_ms.is_some_and(|ts| ts <= wall_now) {
                expired += 1;
                continue;
            }
            total = total
                .checked_add(item.key.len())
                .and_then(|n| n.checked_add(item.value.len()))
                .context("snapshot size overflow")?;
            if total > self.shared.max_bytes {
                bail!("snapshot exceeds configured cache limit");
            }
            let expires = match item.expires_unix_ms {
                Some(ts) => Some(
                    mono_now
                        .checked_add(Duration::from_millis(
                            ts.saturating_sub(wall_now).min(u64::MAX as u128) as u64,
                        ))
                        .context("snapshot expiry out of range")?,
                ),
                None => None,
            };
            let key = item.key;
            let generation = values.len() as u64;
            if let Some(deadline) = expires {
                expiry_queue.push(Reverse(ExpiryToken {
                    deadline,
                    key: key.clone(),
                    generation,
                }));
            }
            if values
                .insert(
                    key,
                    Entry {
                        value: item.value,
                        expires,
                        generation,
                    },
                )
                .is_some()
            {
                bail!("snapshot contains duplicate keys");
            }
        }
        let mut state = self
            .shared
            .state
            .lock()
            .map_err(|_| anyhow::anyhow!("cache state poisoned"))?;
        cleanup_expired(&mut state, Instant::now());
        if !state.values.is_empty() {
            bail!("cannot restore into a nonempty cache");
        }
        let restored = values.len();
        state.values = values;
        state.expiry_queue = expiry_queue;
        state.next_generation = state.values.len() as u64;
        state.bytes = total;
        Ok(RestoreResult { restored, expired })
    }

    /// Requests shutdown and waits for the listener thread to finish.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        if let Some(t) = self.cleanup_thread.take() {
            let _ = t.join();
        }
    }
}
impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Starts a local-only cache on the given port. Port zero selects an available port.
pub fn start(port: u16, max_bytes: usize) -> Result<ServerHandle> {
    if max_bytes == 0 {
        bail!("cache memory limit must be greater than zero");
    }
    let listener = TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port))
        .with_context(|| format!("binding local cache port {port}"))?;
    listener
        .set_nonblocking(true)
        .context("setting cache listener nonblocking")?;
    let addr = listener
        .local_addr()
        .context("reading cache listener address")?;
    if !addr.ip().is_loopback() {
        bail!("cache listener must bind to loopback");
    }
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    let shared = Arc::new(Shared {
        state: Mutex::new(State::default()),
        max_bytes,
        clients: AtomicUsize::new(0),
    });
    let listener_shared = shared.clone();
    let thread = thread::Builder::new()
        .name("lmb-cache-listener".into())
        .spawn(move || {
            while !signal.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let prior = listener_shared.clients.fetch_add(1, Ordering::AcqRel);
                        if prior >= MAX_CLIENTS {
                            listener_shared.clients.fetch_sub(1, Ordering::AcqRel);
                            drop(stream);
                            continue;
                        }
                        let s = listener_shared.clone();
                        let spawned = thread::Builder::new()
                            .name("lmb-cache-client".into())
                            .spawn(move || {
                                let _guard = ClientGuard(s.clone());
                                let _ = serve_client(stream, &s);
                            });
                        if spawned.is_err() {
                            listener_shared.clients.fetch_sub(1, Ordering::AcqRel);
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => thread::sleep(Duration::from_millis(50)),
                }
            }
        })
        .context("starting cache listener thread")?;
    let cleanup_signal = stop.clone();
    let cleanup_shared = shared.clone();
    let cleanup_thread = thread::Builder::new()
        .name("lmb-cache-expiry-cleanup".into())
        .spawn(move || {
            while !cleanup_signal.load(Ordering::Acquire) {
                thread::sleep(EXPIRY_SCAN_INTERVAL);
                if cleanup_signal.load(Ordering::Acquire) {
                    break;
                }
                if let Ok(mut state) = cleanup_shared.state.lock() {
                    cleanup_expired(&mut state, Instant::now());
                }
            }
        })
        .context("starting cache expiry cleanup thread")?;
    Ok(ServerHandle {
        addr,
        stop,
        thread: Some(thread),
        cleanup_thread: Some(cleanup_thread),
        shared,
    })
}
struct ClientGuard(Arc<Shared>);
impl Drop for ClientGuard {
    fn drop(&mut self) {
        self.0.clients.fetch_sub(1, Ordering::AcqRel);
    }
}

fn serve_client(stream: TcpStream, shared: &Shared) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(15)))?;
    stream.set_write_timeout(Some(Duration::from_secs(15)))?;
    let writer = stream.try_clone()?;
    let mut reader = BufReader::new(stream);
    let mut writer = writer;
    loop {
        let args = match read_command(&mut reader) {
            Ok(Some(v)) => v,
            Ok(None) => return Ok(()),
            Err(e) => {
                shared
                    .state
                    .lock()
                    .map_err(|_| anyhow::anyhow!("cache lock poisoned"))?
                    .counters
                    .errors += 1;
                let _ = write_error(&mut writer, &format!("ERR {e}"));
                return Err(e);
            }
        };
        let response = execute(&args, shared);
        writer.write_all(&response).context("writing cache reply")?;
    }
}

fn read_line<R: Read>(r: &mut R) -> Result<Option<Vec<u8>>> {
    let mut out = Vec::new();
    loop {
        let mut b = [0u8; 1];
        match r.read_exact(&mut b) {
            Ok(()) => {
                out.push(b[0]);
                if out.len() > MAX_LINE {
                    bail!("protocol line exceeds {MAX_LINE} bytes");
                }
                if out.ends_with(b"\r\n") {
                    out.truncate(out.len() - 2);
                    return Ok(Some(out));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof && out.is_empty() => {
                return Ok(None);
            }
            Err(e) => return Err(e).context("reading protocol line"),
        }
    }
}
fn read_command<R: Read>(r: &mut R) -> Result<Option<Vec<Vec<u8>>>> {
    let Some(header) = read_line(r)? else {
        return Ok(None);
    };
    if header.first() != Some(&b'*') {
        bail!("expected RESP array request");
    }
    let count: usize = std::str::from_utf8(&header[1..])
        .context("invalid array length")?
        .parse()
        .context("invalid array length")?;
    if count == 0 || count > MAX_ARGS {
        bail!("argument count must be 1..={MAX_ARGS}");
    }
    let mut args = Vec::with_capacity(count);
    let mut total = 0usize;
    for _ in 0..count {
        let h = read_line(r)?.context("truncated bulk header")?;
        if h.first() != Some(&b'$') {
            bail!("expected RESP bulk string");
        }
        let len: usize = std::str::from_utf8(&h[1..])
            .context("invalid bulk length")?
            .parse()
            .context("invalid bulk length")?;
        if len > MAX_BULK {
            bail!("bulk string exceeds {MAX_BULK} bytes");
        }
        total = total.checked_add(len).context("request size overflow")?;
        if total > MAX_BULK {
            bail!("request exceeds {MAX_BULK} bytes");
        }
        let mut arg = vec![0; len];
        r.read_exact(&mut arg).context("reading bulk string")?;
        let mut crlf = [0; 2];
        r.read_exact(&mut crlf).context("reading bulk terminator")?;
        if crlf != *b"\r\n" {
            bail!("invalid bulk terminator");
        }
        args.push(arg);
    }
    Ok(Some(args))
}
fn simple(s: &str) -> Vec<u8> {
    format!("+{s}\r\n").into_bytes()
}
fn integer(n: i64) -> Vec<u8> {
    format!(":{n}\r\n").into_bytes()
}
fn write_error<W: Write>(w: &mut W, s: &str) -> Result<()> {
    let safe = s.replace(['\r', '\n'], " ");
    write!(w, "-{safe}\r\n")?;
    Ok(())
}
fn deadline(duration: Duration) -> Result<Instant> {
    Instant::now()
        .checked_add(duration)
        .context("ERR expiry is outside the supported time range")
}
fn bulk(v: Option<&[u8]>) -> Vec<u8> {
    match v {
        None => b"$-1\r\n".to_vec(),
        Some(b) => {
            let mut out = format!("${}\r\n", b.len()).into_bytes();
            out.extend_from_slice(b);
            out.extend_from_slice(b"\r\n");
            out
        }
    }
}
fn arg(a: &[Vec<u8>], i: usize) -> Result<&[u8]> {
    a.get(i)
        .map(Vec::as_slice)
        .ok_or_else(|| anyhow::anyhow!("ERR wrong number of arguments"))
}
fn text(a: &[Vec<u8>], i: usize) -> Result<&str> {
    std::str::from_utf8(arg(a, i)?).context("ERR argument must be UTF-8")
}
fn purge_expired(s: &mut State, key: &str) {
    if s.values
        .get(key)
        .is_some_and(|e| e.expires.is_some_and(|t| t <= Instant::now()))
        && let Some(e) = s.values.remove(key)
    {
        s.bytes = s.bytes.saturating_sub(key.len() + e.value.len());
    }
}
fn cleanup_expired(s: &mut State, now: Instant) {
    while s
        .expiry_queue
        .peek()
        .is_some_and(|Reverse(token)| token.deadline <= now)
    {
        let Reverse(token) = s.expiry_queue.pop().expect("peeked expiry token");
        let current = s.values.get(&token.key).is_some_and(|entry| {
            entry.generation == token.generation && entry.expires == Some(token.deadline)
        });
        if current && let Some(entry) = s.values.remove(&token.key) {
            s.bytes = s.bytes.saturating_sub(token.key.len() + entry.value.len());
        }
    }
}
fn allocate_generation(s: &mut State) -> u64 {
    let generation = s.next_generation;
    s.next_generation = s.next_generation.wrapping_add(1);
    generation
}
fn schedule_expiry(s: &mut State, key: &str, deadline: Instant, generation: u64) {
    s.expiry_queue.push(Reverse(ExpiryToken {
        deadline,
        key: key.to_owned(),
        generation,
    }));
    let soft_limit = s.values.len().saturating_mul(4).saturating_add(1024);
    if s.expiry_queue.len() > soft_limit {
        s.expiry_queue = s
            .values
            .iter()
            .filter_map(|(key, entry)| {
                entry.expires.map(|deadline| {
                    Reverse(ExpiryToken {
                        deadline,
                        key: key.clone(),
                        generation: entry.generation,
                    })
                })
            })
            .collect();
    }
}
fn execute(args: &[Vec<u8>], shared: &Shared) -> Vec<u8> {
    let started = Instant::now();
    let mut s = match shared.state.lock() {
        Ok(v) => v,
        Err(_) => return b"-ERR cache state poisoned\r\n".to_vec(),
    };
    s.counters.commands += 1;
    let result: Result<Vec<u8>> = (|| {
        let command = text(args, 0)?.to_ascii_uppercase();
        match command.as_str() {
            "PING" => {
                if args.len() == 1 {
                    Ok(simple("PONG"))
                } else if args.len() == 2 {
                    Ok(bulk(Some(&args[1])))
                } else {
                    bail!("ERR wrong number of arguments")
                }
            }
            "SET" => {
                if args.len() != 3 && args.len() != 5 {
                    bail!("ERR SET key value [EX seconds|PX milliseconds]");
                }
                let key = text(args, 1)?.to_owned();
                let value = args[2].clone();
                let expires = if args.len() == 5 {
                    let n: u64 = text(args, 4)?.parse().context("ERR invalid expiry")?;
                    if n == 0 {
                        bail!("ERR expiry must be positive");
                    }
                    match text(args, 3)?.to_ascii_uppercase().as_str() {
                        "EX" => Some(deadline(Duration::from_secs(n))?),
                        "PX" => Some(deadline(Duration::from_millis(n))?),
                        _ => bail!("ERR expected EX or PX"),
                    }
                } else {
                    None
                };
                purge_expired(&mut s, &key);
                let old_size = s.values.get(&key).map(|e| e.value.len()).unwrap_or(0);
                let projected = s
                    .bytes
                    .saturating_sub(key.len() + old_size)
                    .saturating_add(key.len() + value.len());
                if projected > shared.max_bytes {
                    bail!("ERR cache memory limit exceeded");
                }
                s.bytes = projected;
                let generation = allocate_generation(&mut s);
                let key_for_expiry = key.clone();
                s.values.insert(
                    key,
                    Entry {
                        value,
                        expires,
                        generation,
                    },
                );
                if let Some(deadline) = expires {
                    schedule_expiry(&mut s, &key_for_expiry, deadline, generation);
                }
                Ok(simple("OK"))
            }
            "GET" => {
                if args.len() != 2 {
                    bail!("ERR wrong number of arguments");
                }
                let key = text(args, 1)?;
                purge_expired(&mut s, key);
                if let Some(value) = s.values.get(key).map(|e| e.value.clone()) {
                    s.counters.hits += 1;
                    Ok(bulk(Some(&value)))
                } else {
                    s.counters.misses += 1;
                    Ok(bulk(None))
                }
            }
            "DEL" => {
                if args.len() < 2 {
                    bail!("ERR wrong number of arguments");
                }
                let mut n = 0;
                for raw in &args[1..] {
                    let key = std::str::from_utf8(raw).context("ERR key must be UTF-8")?;
                    purge_expired(&mut s, key);
                    if let Some(e) = s.values.remove(key) {
                        s.bytes = s.bytes.saturating_sub(key.len() + e.value.len());
                        n += 1;
                    }
                }
                Ok(integer(n))
            }
            "EXPIRE" | "PEXPIRE" => {
                if args.len() != 3 {
                    bail!("ERR wrong number of arguments");
                }
                let key = text(args, 1)?;
                let n: u64 = text(args, 2)?.parse().context("ERR invalid expiry")?;
                purge_expired(&mut s, key);
                let expires = if n == 0 {
                    Instant::now()
                } else {
                    deadline(if command == "EXPIRE" {
                        Duration::from_secs(n)
                    } else {
                        Duration::from_millis(n)
                    })?
                };
                if s.values.contains_key(key) {
                    let generation = allocate_generation(&mut s);
                    if let Some(e) = s.values.get_mut(key) {
                        e.expires = Some(expires);
                        e.generation = generation;
                    }
                    schedule_expiry(&mut s, key, expires, generation);
                    Ok(integer(1))
                } else {
                    Ok(integer(0))
                }
            }
            "TTL" | "PTTL" => {
                if args.len() != 2 {
                    bail!("ERR wrong number of arguments");
                }
                let key = text(args, 1)?;
                purge_expired(&mut s, key);
                match s.values.get(key).and_then(|e| e.expires) {
                    None if s.values.contains_key(key) => Ok(integer(-1)),
                    None => Ok(integer(-2)),
                    Some(t) => {
                        let ms = t.saturating_duration_since(Instant::now()).as_millis() as i64;
                        Ok(integer(if command == "TTL" { ms / 1000 } else { ms }))
                    }
                }
            }
            "INCR" => {
                if args.len() != 2 {
                    bail!("ERR wrong number of arguments");
                }
                let key = text(args, 1)?.to_owned();
                purge_expired(&mut s, &key);
                let old = s
                    .values
                    .get(&key)
                    .map(|e| {
                        std::str::from_utf8(&e.value)
                            .context("ERR value is not an integer")
                            .and_then(|x| x.parse::<i64>().context("ERR value is not an integer"))
                    })
                    .transpose()?
                    .unwrap_or(0);
                let next = old.checked_add(1).context("ERR integer overflow")?;
                let value = next.to_string().into_bytes();
                let old_size = s.values.get(&key).map(|e| e.value.len()).unwrap_or(0);
                let projected = s
                    .bytes
                    .saturating_sub(key.len() + old_size)
                    .saturating_add(key.len() + value.len());
                if projected > shared.max_bytes {
                    bail!("ERR cache memory limit exceeded");
                }
                let prior = s.values.get(&key).map(|e| (e.expires, e.generation));
                let (expiry, generation) = match prior {
                    Some((expiry, generation)) => (expiry, generation),
                    None => (None, allocate_generation(&mut s)),
                };
                s.bytes = projected;
                s.values.insert(
                    key,
                    Entry {
                        value: value.clone(),
                        expires: expiry,
                        generation,
                    },
                );
                Ok(integer(next))
            }
            "KEYS" => {
                if args.len() != 2 || arg(args, 1)? != b"*" {
                    bail!("ERR this local cache supports KEYS * only");
                }
                let keys: Vec<String> = s.values.keys().cloned().collect();
                for k in keys {
                    purge_expired(&mut s, &k);
                }
                let keys: Vec<String> = s.values.keys().cloned().collect();
                let mut out = format!("*{}\r\n", keys.len()).into_bytes();
                for key in keys {
                    out.extend(bulk(Some(key.as_bytes())));
                }
                Ok(out)
            }
            "INFO" => {
                let info = format!(
                    "commands:{}\nhits:{}\nmisses:{}\nerrors:{}\nkeys:{}\nused_bytes:{}\nmax_bytes:{}\nclients:{}\n",
                    s.counters.commands,
                    s.counters.hits,
                    s.counters.misses,
                    s.counters.errors,
                    s.values.len(),
                    s.bytes,
                    shared.max_bytes,
                    shared.clients.load(Ordering::Relaxed)
                );
                Ok(bulk(Some(info.as_bytes())))
            }
            _ => bail!("ERR unknown command"),
        }
    })();
    let response = match result {
        Ok(reply) => reply,
        Err(e) => {
            s.counters.errors += 1;
            format!("-{}\r\n", e.to_string().replace(['\r', '\n'], " ")).into_bytes()
        }
    };
    let elapsed = started.elapsed().as_nanos();
    let bucket = LATENCY_LIMITS_NS
        .iter()
        .position(|limit| elapsed <= *limit)
        .unwrap_or(LATENCY_BUCKETS - 1);
    s.counters.latency_buckets[bucket] = s.counters.latency_buckets[bucket].saturating_add(1);
    s.counters.latency_count = s.counters.latency_count.saturating_add(1);
    s.counters.latency_sum_ns = s
        .counters
        .latency_sum_ns
        .saturating_add(elapsed.min(u64::MAX as u128) as u64);
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpStream,
    };

    fn command(parts: &[&[u8]]) -> Vec<u8> {
        let mut v = format!("*{}\r\n", parts.len()).into_bytes();
        for part in parts {
            v.extend(format!("${}\r\n", part.len()).as_bytes());
            v.extend(*part);
            v.extend(b"\r\n");
        }
        v
    }
    fn request(stream: &mut TcpStream, args: &[&[u8]]) -> Vec<u8> {
        stream.write_all(&command(args)).unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        if let Some(rest) = line.strip_prefix('$') {
            let n: i32 = rest.trim().parse().unwrap();
            if n < 0 {
                return line.into_bytes();
            }
            let mut body = vec![0; n as usize + 2];
            reader.read_exact(&mut body).unwrap();
            let mut out = line.into_bytes();
            out.extend(body);
            out
        } else {
            line.into_bytes()
        }
    }
    #[test]
    fn resp_server_supports_ping_binary_get_set_delete_ttl_and_info() {
        let mut server = start(0, 4096).unwrap();
        assert!(server.addr().ip().is_loopback());
        let mut c = TcpStream::connect(server.addr()).unwrap();
        assert_eq!(request(&mut c, &[b"PING"]), b"+PONG\r\n");
        assert_eq!(request(&mut c, &[b"SET", b"k", b"a\0b"]), b"+OK\r\n");
        assert_eq!(request(&mut c, &[b"GET", b"k"]), b"$3\r\na\0b\r\n");
        assert_eq!(request(&mut c, &[b"PEXPIRE", b"k", b"10"]), b":1\r\n");
        thread::sleep(Duration::from_millis(20));
        assert_eq!(request(&mut c, &[b"GET", b"k"]), b"$-1\r\n");
        assert_eq!(request(&mut c, &[b"SET", b"n", b"3"]), b"+OK\r\n");
        assert!(
            request(
                &mut c,
                &[b"SET", b"huge", b"value", b"EX", b"18446744073709551615"]
            )
            .starts_with(b"-ERR expiry is outside")
        );
        assert_eq!(request(&mut c, &[b"INCR", b"n"]), b":4\r\n");
        assert_eq!(request(&mut c, &[b"DEL", b"n"]), b":1\r\n");
        assert!(request(&mut c, &[b"INFO"]).starts_with(b"$"));
        server.stop();
    }
    #[test]
    fn cap_rejects_oversize_writes_and_bad_commands_return_errors() {
        let mut server = start(0, 4).unwrap();
        let mut c = TcpStream::connect(server.addr()).unwrap();
        assert!(request(&mut c, &[b"SET", b"k", b"long"]).starts_with(b"-ERR cache memory limit"));
        assert!(request(&mut c, &[b"NOPE"]).starts_with(b"-ERR unknown command"));
        server.stop();
    }
    #[test]
    fn accepts_pipelined_commands_in_order() {
        let mut server = start(0, 1024).unwrap();
        let mut c = TcpStream::connect(server.addr()).unwrap();
        let mut batch = command(&[b"SET", b"pipe", b"yes"]);
        batch.extend(command(&[b"GET", b"pipe"]));
        c.write_all(&batch).unwrap();
        let mut reader = BufReader::new(c);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, "+OK\r\n");
        line.clear();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, "$3\r\n");
        let mut payload = [0; 5];
        reader.read_exact(&mut payload).unwrap();
        assert_eq!(&payload, b"yes\r\n");
        server.stop();
    }
    #[test]
    fn active_expiry_removes_values_and_reduces_byte_accounting() {
        let mut server = start(0, 1024).unwrap();
        let mut c = TcpStream::connect(server.addr()).unwrap();
        assert_eq!(
            request(&mut c, &[b"SET", b"expire", b"value", b"PX", b"20"]),
            b"+OK\r\n"
        );
        assert_eq!(server.metrics().used_bytes, 11);
        let deadline = Instant::now() + Duration::from_secs(2);
        while server.metrics().keys != 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        let metrics = server.metrics();
        assert_eq!(metrics.keys, 0);
        assert_eq!(metrics.used_bytes, 0);
        server.stop();
    }
    #[test]
    fn stale_expiry_tokens_do_not_remove_refreshed_keys_and_incr_keeps_ttl() {
        let mut server = start(0, 1024).unwrap();
        let mut c = TcpStream::connect(server.addr()).unwrap();
        assert_eq!(
            request(&mut c, &[b"SET", b"refresh", b"alive", b"PX", b"30"]),
            b"+OK\r\n"
        );
        assert_eq!(
            request(&mut c, &[b"PEXPIRE", b"refresh", b"250"]),
            b":1\r\n"
        );
        thread::sleep(Duration::from_millis(80));
        assert_eq!(request(&mut c, &[b"GET", b"refresh"]), b"$5\r\nalive\r\n");

        assert_eq!(
            request(&mut c, &[b"SET", b"counter", b"1", b"PX", b"250"]),
            b"+OK\r\n"
        );
        assert_eq!(request(&mut c, &[b"INCR", b"counter"]), b":2\r\n");
        thread::sleep(Duration::from_millis(80));
        assert_eq!(request(&mut c, &[b"GET", b"counter"]), b"$1\r\n2\r\n");

        let deadline = Instant::now() + Duration::from_secs(2);
        while server.metrics().keys != 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(server.metrics().used_bytes, 0);
        server.stop();
    }
    #[test]
    fn refuses_zero_memory_limit_and_port_conflict() {
        assert!(start(0, 0).is_err());
        let server = start(0, 1024).unwrap();
        assert!(start(server.addr().port(), 1024).is_err());
    }
    #[test]
    fn metrics_snapshot_tracks_commands_keys_bytes_and_get_hits() {
        let mut server = start(0, 1024).unwrap();
        let mut c = TcpStream::connect(server.addr()).unwrap();
        request(&mut c, &[b"SET", b"key", b"value"]);
        request(&mut c, &[b"GET", b"key"]);
        let m = server.metrics();
        assert_eq!(m.commands, 2);
        assert_eq!(m.hits, 1);
        assert_eq!(m.keys, 1);
        assert_eq!(m.used_bytes, 8);
        assert_eq!(m.max_bytes, 1024);
        assert_eq!(m.latency_count, 2);
        assert_eq!(m.latency_buckets.iter().sum::<u64>(), 2);
        assert!(m.latency_sum_ns > 0);
        server.stop();
    }
    #[test]
    fn snapshot_round_trip_validation_expiry_and_atomic_path() {
        let dir = std::env::temp_dir().join(format!(
            "cache-snapshot-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("snapshot.json");
        let mut source = start(0, 128).unwrap();
        {
            let mut c = TcpStream::connect(source.addr()).unwrap();
            request(&mut c, &[b"SET", b"alpha", b"one"]);
            request(&mut c, &[b"SET", b"old", b"value", b"PX", b"30"]);
        }
        source.export_snapshot(&path).unwrap();
        thread::sleep(Duration::from_millis(50));
        assert!(!dir.join(".snapshot.json.tmp").exists());
        let mut target = start(0, 128).unwrap();
        let restored = target.import_snapshot(&path).unwrap();
        assert_eq!(
            restored,
            RestoreResult {
                restored: 1,
                expired: 1
            }
        );
        assert!(target.import_snapshot(&path).is_err());
        let original = fs::read(&path).unwrap();
        let mut doc: SnapshotDocument = serde_json::from_slice(&original).unwrap();
        doc.checksum = "bad".into();
        fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
        let mut empty = start(0, 128).unwrap();
        assert!(empty.import_snapshot(&path).is_err());
        doc.checksum = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&doc.payload).unwrap())
        );
        doc.payload.version = 999;
        fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
        assert!(empty.import_snapshot(&path).is_err());
        fs::write(&path, &original).unwrap();
        let mut small = start(0, 4).unwrap();
        assert!(small.import_snapshot(&path).is_err());
        assert!(
            source
                .export_snapshot(dir.join("missing").join("out.json"))
                .is_err()
        );
        assert!(!dir.join("missing").exists());
        source.stop();
        target.stop();
        empty.stop();
        small.stop();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn malformed_resp_frames_are_rejected_and_counted() {
        let mut server = start(0, 1024).unwrap();
        for malformed in [
            b"+PING\r\n".as_slice(),
            b"*0\r\n",
            b"*1\r\n$2\r\nX!\r\n",
            b"*1\r\n$-1\r\n",
        ] {
            let mut stream = TcpStream::connect(server.addr()).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            stream.write_all(malformed).unwrap();
            let mut reader = BufReader::new(stream);
            let mut response = String::new();
            reader.read_line(&mut response).unwrap();
            assert!(
                response.starts_with("-ERR "),
                "unexpected reply: {response:?}"
            );
        }
        assert_eq!(server.metrics().errors, 4);
        server.stop();
    }

    #[test]
    fn concurrent_clients_can_write_and_read_without_lost_commands() {
        let mut server = start(0, 64 * 1024).unwrap();
        let addr = server.addr();
        let workers: Vec<_> = (0..8)
            .map(|worker| {
                thread::spawn(move || {
                    let mut stream = TcpStream::connect(addr).unwrap();
                    for item in 0..20 {
                        let key = format!("{worker}-{item}");
                        assert_eq!(
                            request(&mut stream, &[b"SET", key.as_bytes(), b"ok"]),
                            b"+OK\r\n"
                        );
                        assert_eq!(
                            request(&mut stream, &[b"GET", key.as_bytes()]),
                            b"$2\r\nok\r\n"
                        );
                    }
                })
            })
            .collect();
        for worker in workers {
            worker.join().unwrap();
        }
        let metrics = server.metrics();
        assert_eq!(metrics.commands, 320);
        assert_eq!(metrics.keys, 160);
        assert_eq!(metrics.hits, 160);
        let deadline = Instant::now() + Duration::from_secs(2);
        while server.metrics().clients != 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(server.metrics().clients, 0);
        server.stop();
    }
}
