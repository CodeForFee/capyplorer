use crossbeam_channel::{bounded, unbounded, Sender};
use std::sync::OnceLock;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};

type Job = Box<dyn FnOnce() + Send>;

/// A pool of single-threaded-apartment COM threads.
pub(crate) struct Sta(Sender<Job>);

impl Sta {
    fn new(threads: usize, name: &str) -> Self {
        let (tx, rx) = unbounded::<Job>();
        for i in 0..threads {
            let rx = rx.clone();
            std::thread::Builder::new()
                .name(format!("{name}-{i}"))
                .spawn(move || {
                    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE); }
                    for job in rx {
                        job();
                    }
                })
                .expect("spawn STA thread");
        }
        Sta(tx)
    }

    /// Run `f` on the pool and wait for its result.
    pub(crate) fn run<T: Send + 'static>(&self, f: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = bounded(1);
        let _ = self.0.send(Box::new(move || {
            let _ = tx.send(f());
        }));
        rx.recv().expect("STA worker died")
    }

    /// Fire and forget (dialogs that stay open on their own).
    pub(crate) fn spawn(&self, f: impl FnOnce() + Send + 'static) {
        let _ = self.0.send(Box::new(f));
    }
}

/// Thumbnails, icons and image decoding.
pub(crate) fn imaging() -> &'static Sta {
    static P: OnceLock<Sta> = OnceLock::new();
    P.get_or_init(|| Sta::new(std::thread::available_parallelism().map_or(4, |n| n.get().clamp(2, 6)), "cp-thumb"))
}

/// Context menus and shell dialogs: one thread, a message loop runs while a menu is open.
pub(crate) fn ui() -> &'static Sta {
    static P: OnceLock<Sta> = OnceLock::new();
    P.get_or_init(|| Sta::new(1, "cp-shell-ui"))
}
