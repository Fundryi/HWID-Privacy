use crate::{
    report::compare::{SharedList, shared::List},
    win::{self, http, process::Cancel},
};
use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const SHARED_LIST_URL: &str =
    "https://github.com/Fundryi/HWID-Privacy/raw/main/app/rust/assets/shared-ids.json";
const LIMIT: Duration = Duration::from_secs(3);
const MAX_LIST: u64 = 1024 * 1024;

type Fetch = fn() -> Result<String, String>;

struct Fetcher {
    state: Mutex<State>,
    finished: Condvar,
}

#[derive(Default)]
struct State {
    started: bool,
    running: bool,
    online: Option<Arc<List>>,
}

static FETCHER: Fetcher = Fetcher::new();

pub fn start_background() {
    FETCHER.start(download);
}

pub fn snapshot() -> SharedList {
    FETCHER.snapshot(download, LIMIT)
}

impl Fetcher {
    const fn new() -> Self {
        Self {
            state: Mutex::new(State {
                started: false,
                running: false,
                online: None,
            }),
            finished: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn start(&'static self, fetch: Fetch) {
        {
            let mut state = self.lock();
            if state.started {
                return;
            }
            state.started = true;
            state.running = true;
        }
        if let Err(error) = std::thread::Builder::new()
            .name("shared list".to_owned())
            .spawn(move || self.publish(fetch()))
        {
            self.publish(Err(error.to_string()));
        }
    }

    fn publish(&self, downloaded: Result<String, String>) {
        let chosen = SharedList::built_in_updated()
            .ok_or_else(|| "built-in list unavailable".to_owned())
            .and_then(|built_in| choose(downloaded, &built_in));
        let mut state = self.lock();
        match chosen {
            Ok(list) => state.online = Some(Arc::new(list)),
            Err(error) => win::record(win::Error::msg(
                "Shared ID list",
                format!("{error}; using the built-in list"),
            )),
        }
        state.running = false;
        drop(state);
        self.finished.notify_all();
    }

    fn snapshot(&'static self, fetch: Fetch, limit: Duration) -> SharedList {
        let deadline = Instant::now() + limit;
        self.start(fetch);
        let mut state = self.lock();
        while state.running {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            state = self
                .finished
                .wait_timeout(state, remaining)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        state
            .online
            .clone()
            .map_or_else(SharedList::built_in, SharedList::online)
    }
}

fn download() -> Result<String, String> {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let url = format!("{SHARED_LIST_URL}?cb={seconds}");
    let response = http::download_capped(&url, &Cancel::new(), &mut |_, _| {}, LIMIT, MAX_LIST)
        .map_err(|e| e.to_string())?;
    String::from_utf8(response.bytes).map_err(|e| e.to_string())
}

fn choose(downloaded: Result<String, String>, built_in_updated: &str) -> Result<List, String> {
    let list = List::parse(&downloaded?)?;
    if list.updated.as_str() < built_in_updated {
        return Err(format!(
            "online list ({}) is older than the built-in list ({built_in_updated})",
            list.updated
        ));
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::compare::shared::EMBEDDED;

    fn with_date(date: &str) -> String {
        let mut json: serde_json::Value = serde_json::from_str(EMBEDDED).unwrap();
        json["updated"] = serde_json::json!(date);
        json.to_string()
    }

    #[test]
    fn online_list_wins_only_when_valid_and_not_older() {
        let built_in = List::parse(EMBEDDED).unwrap().updated;
        let newer = choose(Ok(with_date("2099-01-01")), &built_in).unwrap();
        assert_eq!(newer.updated, "2099-01-01");
        assert_eq!(
            choose(Ok(EMBEDDED.to_owned()), &built_in).unwrap().updated,
            built_in
        );
        assert!(
            choose(Ok(with_date("2000-01-01")), &built_in)
                .unwrap_err()
                .contains("older")
        );
        assert!(choose(Ok("{\"version\":1".to_owned()), &built_in).is_err());
        assert!(choose(Ok(with_date("2099-02-30")), &built_in).is_err());
        assert!(
            choose(
                Ok(format!("\u{feff}{}", with_date("2099-01-01"))),
                &built_in
            )
            .is_err()
        );
        assert!(choose(Err("HTTP GET: HTTP status 404".to_owned()), &built_in).is_err());
    }

    #[test]
    fn compare_waits_once_then_keeps_one_snapshot_and_late_results_serve_later_compares() {
        let slow: &'static Fetcher = Box::leak(Box::new(Fetcher::new()));
        let started = Instant::now();
        let first = slow.snapshot(
            || {
                std::thread::sleep(Duration::from_millis(600));
                Ok(with_date("2099-01-01"))
            },
            Duration::from_millis(150),
        );
        assert!(started.elapsed() < Duration::from_millis(500));
        assert!(first.source().contains("built-in"));
        std::thread::sleep(Duration::from_millis(800));
        let later = slow.snapshot(|| unreachable!(), Duration::from_millis(150));
        assert_eq!(later.source(), "Shared list: online (2099-01-01)");
        assert!(first.source().contains("built-in"));

        let failing: &'static Fetcher = Box::leak(Box::new(Fetcher::new()));
        let fallback = failing.snapshot(|| Err("HTTP status 404".to_owned()), LIMIT);
        assert!(fallback.source().contains("built-in"));
    }
}
