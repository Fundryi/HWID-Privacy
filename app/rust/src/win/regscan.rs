//! Read-only recursive registry walk over the loaded machine and user hives.

use super::wide;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, HKEY_USERS, KEY_READ, KEY_WOW64_64KEY, RegCloseKey, RegEnumKeyExW,
    RegEnumValueW, RegOpenKeyExW, RegQueryInfoKeyW,
};
use windows::core::{PCWSTR, PWSTR};

pub const DEADLINE: Duration = Duration::from_secs(60);
pub const MACHINE_ROOTS: [&str; 4] = ["SYSTEM", "SOFTWARE", "HARDWARE", "BCD00000000"];
const GRACE: Duration = Duration::from_secs(1);
const POLL: Duration = Duration::from_millis(50);
const MAX_DATA_BYTES: usize = 16 * 1024 * 1024;
const MAX_KEY_CHARS: usize = 256;
const MAX_VALUE_NAME_CHARS: usize = 16384;
const PROGRESS_STEP: u64 = 4096;
const SPLIT_DEPTH: usize = 12;

pub enum Item<'a> {
    Key {
        path: &'a str,
        name: &'a str,
    },
    Value {
        path: &'a str,
        name: &'a str,
        kind: u32,
        data: &'a [u8],
    },
}

pub type Visit = dyn Fn(&Item<'_>) + Send + Sync;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Cancelled,
    Deadline,
}

#[derive(Debug, Default, Clone)]
pub struct Walk {
    pub keys: u64,
    pub values: u64,
    pub denied: u64,
    pub failed: u64,
    pub hives: usize,
    pub elapsed: Duration,
    pub stopped: Option<Stop>,
}

#[derive(Clone, Copy)]
enum Hive {
    Machine,
    Users,
}

impl Hive {
    fn key(self) -> HKEY {
        match self {
            Self::Machine => HKEY_LOCAL_MACHINE,
            Self::Users => HKEY_USERS,
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::Machine => "HKLM",
            Self::Users => "HKU",
        }
    }
}

struct Task {
    hive: Hive,
    relative: String,
}

struct Key(HKEY);

impl Key {
    fn open(parent: HKEY, name: &[u16]) -> Result<Self, u32> {
        let mut key = HKEY::default();
        // SAFETY: name is NUL-terminated, key is writable and only read rights are requested.
        let status = unsafe {
            RegOpenKeyExW(
                parent,
                PCWSTR(name.as_ptr()),
                None,
                KEY_READ | KEY_WOW64_64KEY,
                &mut key,
            )
        };
        if status == ERROR_SUCCESS {
            Ok(Self(key))
        } else {
            Err(status.0)
        }
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: This is the unique owner of a key opened by RegOpenKeyExW.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

struct Shared {
    queue: Mutex<(VecDeque<Task>, usize)>,
    ready: Condvar,
    idle: AtomicUsize,
    running: AtomicUsize,
    keys: AtomicU64,
    values: AtomicU64,
    denied: AtomicU64,
    failed: AtomicU64,
    hives: AtomicUsize,
    halt: AtomicBool,
    skip: OnceLock<Vec<String>>,
    visit: Arc<Visit>,
}

impl Shared {
    fn halted(&self) -> bool {
        self.halt.load(Ordering::Relaxed)
    }

    fn stop(&self) {
        self.halt.store(true, Ordering::Relaxed);
        self.ready.notify_all();
    }

    fn push(&self, task: Task) {
        self.queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .push_back(task);
        self.ready.notify_one();
    }

    fn next(&self) -> Option<Task> {
        let mut state = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if self.halted() {
                return None;
            }
            if let Some(task) = state.0.pop_front() {
                state.1 += 1;
                return Some(task);
            }
            if state.1 == 0 {
                self.ready.notify_all();
                return None;
            }
            self.idle.fetch_add(1, Ordering::Relaxed);
            state = self
                .ready
                .wait_timeout(state, Duration::from_millis(200))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
            self.idle.fetch_sub(1, Ordering::Relaxed);
        }
    }

    fn done(&self) {
        let mut state = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
        state.1 -= 1;
        if state.1 == 0 && state.0.is_empty() {
            self.ready.notify_all();
        }
    }

    fn skipped(&self, path: &str) -> bool {
        self.skip
            .get()
            .is_some_and(|skip| skip.iter().any(|s| s.eq_ignore_ascii_case(path)))
    }
}

struct Worker<'s> {
    shared: &'s Shared,
    path: String,
    key_name: Vec<u16>,
    value_name: Vec<u16>,
    data: Vec<u8>,
    keys: u64,
    values: u64,
    denied: u64,
    failed: u64,
}

impl<'s> Worker<'s> {
    fn new(shared: &'s Shared) -> Self {
        Self {
            shared,
            path: String::new(),
            key_name: vec![0; MAX_KEY_CHARS + 1],
            value_name: vec![0; MAX_VALUE_NAME_CHARS + 1],
            data: vec![0; 4096],
            keys: 0,
            values: 0,
            denied: 0,
            failed: 0,
        }
    }

    fn run(&mut self) {
        while let Some(task) = self.shared.next() {
            self.path.clear();
            self.path.push_str(task.hive.prefix());
            self.path.push('\\');
            self.path.push_str(&task.relative);
            match Key::open(task.hive.key(), &wide::to_wide(&task.relative)) {
                Ok(key) => self.walk(task.hive, &key, task.relative.matches('\\').count()),
                Err(code) => self.open_failed(code),
            }
            self.shared.done();
        }
        self.flush();
    }

    fn flush(&mut self) {
        let shared = self.shared;
        shared.keys.fetch_add(self.keys, Ordering::Relaxed);
        shared.values.fetch_add(self.values, Ordering::Relaxed);
        shared.denied.fetch_add(self.denied, Ordering::Relaxed);
        shared.failed.fetch_add(self.failed, Ordering::Relaxed);
        self.keys = 0;
        self.values = 0;
        self.denied = 0;
        self.failed = 0;
    }

    fn open_failed(&mut self, code: u32) {
        if code == ERROR_ACCESS_DENIED.0 {
            self.denied += 1;
        } else {
            self.failed += 1;
        }
    }

    fn walk(&mut self, hive: Hive, key: &Key, depth: usize) {
        if self.shared.halted() {
            return;
        }
        self.keys += 1;
        if self.keys >= PROGRESS_STEP {
            self.flush();
        }
        let mut subkeys = 0_u32;
        let mut values = 0_u32;
        let mut max_data = 0_u32;
        // SAFETY: The key is live and every requested output points to a writable u32.
        let status = unsafe {
            RegQueryInfoKeyW(
                key.0,
                None,
                None,
                None,
                Some(&mut subkeys),
                None,
                None,
                Some(&mut values),
                None,
                Some(&mut max_data),
                None,
                None,
            )
        };
        if status != ERROR_SUCCESS {
            self.failed += 1;
            return;
        }
        let wanted = (max_data as usize).min(MAX_DATA_BYTES);
        if self.data.len() < wanted {
            self.data.resize(wanted, 0);
        }
        for index in 0..values {
            if self.shared.halted() {
                return;
            }
            self.value(key, index);
        }
        for index in 0..subkeys {
            if self.shared.halted() {
                return;
            }
            let mut length = self.key_name.len() as u32;
            // SAFETY: The key is live and key_name is writable for length UTF-16 units.
            let status = unsafe {
                RegEnumKeyExW(
                    key.0,
                    index,
                    Some(PWSTR(self.key_name.as_mut_ptr())),
                    &mut length,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if status != ERROR_SUCCESS || length as usize >= self.key_name.len() {
                self.failed += 1;
                continue;
            }
            let length = length as usize;
            let name = String::from_utf16_lossy(&self.key_name[..length]);
            let base = self.path.len();
            (self.shared.visit)(&Item::Key {
                path: &self.path,
                name: &name,
            });
            self.path.push('\\');
            self.path.push_str(&name);
            if self.shared.skipped(&self.path) {
                self.path.truncate(base);
                continue;
            }
            if depth < SPLIT_DEPTH && self.shared.idle.load(Ordering::Relaxed) > 0 {
                let relative = self.path[hive.prefix().len() + 1..].to_owned();
                self.shared.push(Task { hive, relative });
            } else {
                self.key_name[length] = 0;
                match Key::open(key.0, &self.key_name[..=length]) {
                    Ok(child) => self.walk(hive, &child, depth + 1),
                    Err(code) => self.open_failed(code),
                }
            }
            self.path.truncate(base);
        }
    }

    fn value(&mut self, key: &Key, index: u32) {
        for _ in 0..3 {
            let mut name_length = self.value_name.len() as u32;
            let mut kind = 0_u32;
            let mut data_length = self.data.len() as u32;
            // SAFETY: The key is live; name and data buffers are writable for the passed sizes.
            let status = unsafe {
                RegEnumValueW(
                    key.0,
                    index,
                    Some(PWSTR(self.value_name.as_mut_ptr())),
                    &mut name_length,
                    None,
                    Some(&mut kind),
                    Some(self.data.as_mut_ptr()),
                    Some(&mut data_length),
                )
            };
            if status == ERROR_MORE_DATA {
                let wanted = data_length as usize;
                if wanted <= self.data.len() || wanted > MAX_DATA_BYTES {
                    self.failed += 1;
                    return;
                }
                self.data.resize(wanted, 0);
                continue;
            }
            if status == ERROR_NO_MORE_ITEMS {
                return;
            }
            if status != ERROR_SUCCESS
                || name_length as usize >= self.value_name.len()
                || data_length as usize > self.data.len()
            {
                self.failed += 1;
                return;
            }
            self.values += 1;
            let name = String::from_utf16_lossy(&self.value_name[..name_length as usize]);
            (self.shared.visit)(&Item::Value {
                path: &self.path,
                name: &name,
                kind,
                data: &self.data[..data_length as usize],
            });
            return;
        }
        self.failed += 1;
    }
}

fn user_hives(shared: &Shared) -> Vec<String> {
    let mut names = Vec::new();
    let mut buffer = vec![0_u16; MAX_KEY_CHARS + 1];
    for index in 0.. {
        if shared.halted() {
            break;
        }
        let mut length = buffer.len() as u32;
        // SAFETY: HKEY_USERS is predefined and buffer is writable for length UTF-16 units.
        let status = unsafe {
            RegEnumKeyExW(
                HKEY_USERS,
                index,
                Some(PWSTR(buffer.as_mut_ptr())),
                &mut length,
                None,
                None,
                None,
                None,
            )
        };
        if status != ERROR_SUCCESS || length as usize >= buffer.len() {
            if status != ERROR_NO_MORE_ITEMS {
                super::record(super::Error::msg(
                    "RegEnumKeyExW",
                    format!("HKU enumeration stopped with code {}", status.0),
                ));
            }
            break;
        }
        names.push(String::from_utf16_lossy(&buffer[..length as usize]));
    }
    names
}

fn spawn(shared: &Arc<Shared>, name: &str, body: impl FnOnce(&Shared) + Send + 'static) {
    shared.running.fetch_add(1, Ordering::SeqCst);
    let owned = shared.clone();
    let spawned = std::thread::Builder::new()
        .name(name.to_owned())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            body(&owned);
            owned.running.fetch_sub(1, Ordering::SeqCst);
        });
    if let Err(error) = spawned {
        shared.running.fetch_sub(1, Ordering::SeqCst);
        super::record(super::Error::msg("regscan thread", error.to_string()));
    }
}

fn coordinate(shared: &Arc<Shared>) {
    let users = user_hives(shared);
    shared.hives.store(users.len(), Ordering::Relaxed);
    for name in &users {
        (shared.visit)(&Item::Key { path: "HKU", name });
    }
    let mut skip = vec![r"HKLM\SYSTEM\CurrentControlSet".to_owned()];
    if users.iter().any(|name| name == ".DEFAULT") {
        skip.push(r"HKU\S-1-5-18".to_owned());
    }
    for name in &users {
        if let Some(owner) = name.strip_suffix("_Classes") {
            skip.push(format!(r"HKU\{owner}\Software\Classes"));
        }
    }
    let user_tasks: Vec<Task> = users
        .iter()
        .filter(|name| !skip.iter().any(|s| s == &format!(r"HKU\{name}")))
        .map(|name| Task {
            hive: Hive::Users,
            relative: name.clone(),
        })
        .collect();
    let _ = shared.skip.set(skip);
    {
        let mut queue = shared.queue.lock().unwrap_or_else(PoisonError::into_inner);
        queue.0.extend(MACHINE_ROOTS.iter().map(|root| Task {
            hive: Hive::Machine,
            relative: (*root).to_owned(),
        }));
        queue.0.extend(user_tasks);
    }
    let threads = std::thread::available_parallelism()
        .map_or(4, usize::from)
        .clamp(2, 16);
    for _ in 0..threads {
        spawn(shared, "regscan", |shared| Worker::new(shared).run());
    }
}

/// Walks HKLM\SYSTEM, SOFTWARE, HARDWARE, BCD00000000 and every loaded HKU hive read-only.
/// Returns by the deadline plus a short grace even when a worker is stuck in a registry call.
pub fn walk(cancel: &AtomicBool, progress: &(dyn Fn(u64) + Sync), visit: Arc<Visit>) -> Walk {
    let started = Instant::now();
    let shared = Arc::new(Shared {
        queue: Mutex::new((VecDeque::new(), 0)),
        ready: Condvar::new(),
        idle: AtomicUsize::new(0),
        running: AtomicUsize::new(0),
        keys: AtomicU64::new(0),
        values: AtomicU64::new(0),
        denied: AtomicU64::new(0),
        failed: AtomicU64::new(0),
        hives: AtomicUsize::new(0),
        halt: AtomicBool::new(false),
        skip: OnceLock::new(),
        visit,
    });
    let coordinator = shared.clone();
    spawn(&shared, "regscan hives", move |_| coordinate(&coordinator));
    let mut stopped = None;
    let mut halted_at = None;
    while shared.running.load(Ordering::SeqCst) > 0 {
        if let Some(at) = halted_at {
            if Instant::now().duration_since(at) >= GRACE {
                break;
            }
        } else if cancel.load(Ordering::Relaxed) {
            stopped = Some(Stop::Cancelled);
        } else if started.elapsed() >= DEADLINE {
            stopped = Some(Stop::Deadline);
        }
        if stopped.is_some() && halted_at.is_none() {
            shared.stop();
            halted_at = Some(Instant::now());
        }
        progress(shared.keys.load(Ordering::Relaxed));
        std::thread::sleep(POLL);
    }
    shared.stop();
    let keys = shared.keys.load(Ordering::Relaxed);
    progress(keys);
    Walk {
        keys,
        values: shared.values.load(Ordering::Relaxed),
        denied: shared.denied.load(Ordering::Relaxed),
        failed: shared.failed.load(Ordering::Relaxed),
        hives: shared.hives.load(Ordering::Relaxed),
        elapsed: started.elapsed(),
        stopped,
    }
}
