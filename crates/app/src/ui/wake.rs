//! Executor-agnostic lock-free wake signal bridging background OS/Tokio threads
//! (daemon IPC, system tray) directly to GPUI's foreground async executor.
use futures_util::task::AtomicWaker;
use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll},
};

#[derive(Clone, Default)]
pub struct WakeSignal {
    inner: Arc<WakeInner>,
}

#[derive(Default)]
struct WakeInner {
    pending: AtomicBool,
    waker: AtomicWaker,
}

impl WakeSignal {
    pub fn new() -> Self {
        Self::default()
    }

    /// Signal the waiter from any thread (lock-free, coalesces bursts).
    pub fn notify(&self) {
        self.inner.pending.store(true, Ordering::Release);
        self.inner.waker.wake();
    }

    /// Return a `Future` that completes once `notify()` has been called.
    pub fn notified(&self) -> Notified<'_> {
        Notified { inner: &self.inner }
    }
}

pub struct Notified<'a> {
    inner: &'a WakeInner,
}

impl Future for Notified<'_> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.inner.pending.swap(false, Ordering::AcqRel) {
            return Poll::Ready(());
        }
        self.inner.waker.register(cx.waker());
        if self.inner.pending.swap(false, Ordering::AcqRel) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::task::{Wake, Waker};

    struct CountWaker(AtomicUsize);
    impl Wake for CountWaker {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn wake_signal_wakes_pending_future_and_coalesces_bursts() {
        let sig = WakeSignal::new();
        let counter = Arc::new(CountWaker(AtomicUsize::new(0)));
        let waker = Waker::from(counter.clone());
        let mut cx = Context::from_waker(&waker);

        let mut fut = sig.notified();
        assert!(Pin::new(&mut fut).poll(&mut cx).is_pending());

        // Multiple notifications coalesce into one wake + one readiness.
        sig.notify();
        sig.notify();
        sig.notify();
        assert_eq!(counter.0.load(Ordering::SeqCst), 1);
        assert!(Pin::new(&mut fut).poll(&mut cx).is_ready());

        // Subsequent poll returns Pending until notified again.
        let mut fut2 = sig.notified();
        assert!(Pin::new(&mut fut2).poll(&mut cx).is_pending());
    }
}
