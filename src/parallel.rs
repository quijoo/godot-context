use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Process `items` in parallel using scoped threads, returning results in the exact
/// original order of `items`.
pub fn par_map<T, R, F>(items: &[T], f: F) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(&T) -> R + Sync,
{
    let len = items.len();
    if len <= 1 {
        return items.iter().map(f).collect();
    }

    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(len);

    if workers <= 1 {
        return items.iter().map(f).collect();
    }

    let next_idx = AtomicUsize::new(0);
    let results: Vec<Mutex<Option<R>>> = (0..len).map(|_| Mutex::new(None)).collect();

    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                loop {
                    let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                    if idx >= len {
                        break;
                    }
                    let res = f(&items[idx]);
                    *results[idx].lock().unwrap() = Some(res);
                }
            });
        }
    });

    results
        .into_iter()
        .map(|slot| slot.into_inner().unwrap().expect("missing parallel result"))
        .collect()
}
