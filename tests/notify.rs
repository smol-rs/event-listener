use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::Context;

use event_listener::{Event, EventListener};
use waker_fn::waker_fn;

#[cfg(target_family = "wasm")]
use wasm_bindgen_test::wasm_bindgen_test as test;

fn is_notified(listener: &mut EventListener) -> bool {
    let waker = waker_fn(|| ());
    Pin::new(listener)
        .poll(&mut Context::from_waker(&waker))
        .is_ready()
}

#[test]
fn notify() {
    let event = Event::new();

    let mut l1 = event.listen();
    let mut l2 = event.listen();
    let mut l3 = event.listen();

    assert!(!is_notified(&mut l1));
    assert!(!is_notified(&mut l2));
    assert!(!is_notified(&mut l3));

    assert_eq!(event.notify(2), 2);
    assert_eq!(event.notify(1), 0);

    assert!(is_notified(&mut l1));
    assert!(is_notified(&mut l2));
    assert!(!is_notified(&mut l3));
}

#[cfg(all(feature = "std", panic = "unwind", not(target_family = "wasm")))]
#[test]
fn a_missing_tag_does_not_skip_a_listener() {
    use event_listener::{IntoNotification, Listener};
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::sync::atomic::{AtomicUsize, Ordering};

    let event = Event::<u8>::with_tag();
    let mut first = event.listen();
    let second = event.listen();
    let wakes = Arc::new(AtomicUsize::new(0));
    let observed = wakes.clone();
    let waker = waker_fn(move || {
        observed.fetch_add(1, Ordering::Relaxed);
    });
    assert!(Pin::new(&mut first)
        .poll(&mut Context::from_waker(&waker))
        .is_pending());
    let mut tags = Some(1);
    let notified = catch_unwind(AssertUnwindSafe(|| {
        event.notify(2.tag_with(|| tags.take().expect("no more tags")))
    }));

    assert!(notified.is_err());
    assert_eq!(wakes.load(Ordering::Relaxed), 1);
    assert_eq!(first.wait(), 1);
    assert_eq!(event.notify(1.tag(2)), 1);
    assert_eq!(second.wait(), 2);
}

#[cfg(all(panic = "unwind", not(target_family = "wasm")))]
#[test]
fn a_notification_survives_a_task_unwinding() {
    use std::panic::{catch_unwind, AssertUnwindSafe};

    let event = Event::new();
    let first = event.listen();
    let mut second = event.listen();
    let mut third = event.listen();
    let waker = waker_fn(|| panic!("task cancelled"));
    assert!(Pin::new(&mut second)
        .poll(&mut Context::from_waker(&waker))
        .is_pending());

    assert_eq!(event.notify(1), 1);
    // Forwarding the first listener's notification wakes the second listener.
    assert!(catch_unwind(AssertUnwindSafe(|| drop(first))).is_err());
    assert!(is_notified(&mut second));
    #[cfg(feature = "std")]
    assert_eq!(event.total_listeners(), 1);
    assert!(!is_notified(&mut third));
}

#[test]
fn notify_additional() {
    let event = Event::new();

    let mut l1 = event.listen();
    let mut l2 = event.listen();
    let mut l3 = event.listen();

    assert_eq!(event.notify_additional(1), 1);
    assert_eq!(event.notify(1), 0);
    assert_eq!(event.notify_additional(1), 1);

    assert!(is_notified(&mut l1));
    assert!(is_notified(&mut l2));
    assert!(!is_notified(&mut l3));
}

#[test]
fn notify_one() {
    let event = Event::new();

    let mut l1 = event.listen();
    let mut l2 = event.listen();

    assert!(!is_notified(&mut l1));
    assert!(!is_notified(&mut l2));

    assert_eq!(event.notify(1), 1);
    assert!(is_notified(&mut l1));
    assert!(!is_notified(&mut l2));

    assert_eq!(event.notify(1), 1);
    assert!(is_notified(&mut l2));
}

#[test]
fn notify_all() {
    let event = Event::new();

    let mut l1 = event.listen();
    let mut l2 = event.listen();

    assert!(!is_notified(&mut l1));
    assert!(!is_notified(&mut l2));

    assert_eq!(event.notify(usize::MAX), 2);
    assert!(is_notified(&mut l1));
    assert!(is_notified(&mut l2));
}

#[test]
fn drop_notified() {
    let event = Event::new();

    let l1 = event.listen();
    let mut l2 = event.listen();
    let mut l3 = event.listen();

    assert_eq!(event.notify(1), 1);
    drop(l1);
    assert!(is_notified(&mut l2));
    assert!(!is_notified(&mut l3));
}

#[test]
fn drop_notified2() {
    let event = Event::new();

    let l1 = event.listen();
    let mut l2 = event.listen();
    let mut l3 = event.listen();

    assert_eq!(event.notify(2), 2);
    drop(l1);
    assert!(is_notified(&mut l2));
    assert!(!is_notified(&mut l3));
}

#[test]
fn drop_notified_additional() {
    let event = Event::new();

    let l1 = event.listen();
    let mut l2 = event.listen();
    let mut l3 = event.listen();
    let mut l4 = event.listen();

    assert_eq!(event.notify_additional(1), 1);
    assert_eq!(event.notify(2), 1);
    drop(l1);
    assert!(is_notified(&mut l2));
    assert!(is_notified(&mut l3));
    assert!(!is_notified(&mut l4));
}

#[test]
fn drop_non_notified() {
    let event = Event::new();

    let mut l1 = event.listen();
    let mut l2 = event.listen();
    let l3 = event.listen();

    assert_eq!(event.notify(1), 1);
    drop(l3);
    assert!(is_notified(&mut l1));
    assert!(!is_notified(&mut l2));
}

#[test]
fn notify_all_fair() {
    let event = Event::new();
    let v = Arc::new(Mutex::new(vec![]));

    let mut l1 = event.listen();
    let mut l2 = event.listen();
    let mut l3 = event.listen();

    let waker1 = {
        let v = v.clone();
        waker_fn(move || v.lock().unwrap().push(1))
    };
    let waker2 = {
        let v = v.clone();
        waker_fn(move || v.lock().unwrap().push(2))
    };
    let waker3 = {
        let v = v.clone();
        waker_fn(move || v.lock().unwrap().push(3))
    };

    assert!(Pin::new(&mut l1)
        .poll(&mut Context::from_waker(&waker1))
        .is_pending());
    assert!(Pin::new(&mut l2)
        .poll(&mut Context::from_waker(&waker2))
        .is_pending());
    assert!(Pin::new(&mut l3)
        .poll(&mut Context::from_waker(&waker3))
        .is_pending());

    assert_eq!(event.notify(usize::MAX), 3);
    assert_eq!(&*v.lock().unwrap(), &[1, 2, 3]);

    assert!(Pin::new(&mut l1)
        .poll(&mut Context::from_waker(&waker1))
        .is_ready());
    assert!(Pin::new(&mut l2)
        .poll(&mut Context::from_waker(&waker2))
        .is_ready());
    assert!(Pin::new(&mut l3)
        .poll(&mut Context::from_waker(&waker3))
        .is_ready());
}

#[test]
fn wake_and_replacement_observe_an_unlocked_event() {
    // Debug uses a non-blocking inspection of the list, so checking the
    // callback boundary never waits for another thread to release the lock.
    struct ObserveDrop(Arc<Event>, Arc<Mutex<Vec<String>>>);

    impl Drop for ObserveDrop {
        fn drop(&mut self) {
            self.1.lock().unwrap().push(format!("{:?}", self.0));
        }
    }

    let event = Arc::new(Event::new());
    let observations = Arc::new(Mutex::new(Vec::new()));
    let mut listener = event.listen();
    let on_drop = ObserveDrop(event.clone(), observations.clone());
    let first = waker_fn(move || {
        let _ = &on_drop;
    });
    assert!(Pin::new(&mut listener)
        .poll(&mut Context::from_waker(&first))
        .is_pending());
    drop(first);

    let event_for_wake = event.clone();
    let observed = observations.clone();
    let second = waker_fn(move || {
        observed
            .lock()
            .unwrap()
            .push(format!("{:?}", event_for_wake));
    });
    assert!(Pin::new(&mut listener)
        .poll(&mut Context::from_waker(&second))
        .is_pending());
    assert_eq!(event.notify(1), 1);
    assert!(is_notified(&mut listener));

    let observations = observations.lock().unwrap();
    assert_eq!(observations.len(), 2);
    assert!(observations
        .iter()
        .all(|value| value.contains("listeners_total: 1")));
}

#[test]
fn repeated_registration_does_not_clone_the_same_waker() {
    use std::ptr;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::task::{RawWaker, RawWakerVTable, Waker};

    static CLONES: AtomicUsize = AtomicUsize::new(0);
    static VTABLE: RawWakerVTable = RawWakerVTable::new(
        |_| {
            CLONES.fetch_add(1, Ordering::Relaxed);
            RawWaker::new(ptr::null(), &VTABLE)
        },
        |_| {},
        |_| {},
        |_| {},
    );
    // SAFETY: The vtable uses only a static atomic and never reads its data pointer.
    let counted = unsafe { Waker::from_raw(RawWaker::new(ptr::null(), &VTABLE)) };
    let other = waker_fn(|| {});
    let event = Event::new();
    let mut listener = event.listen();

    for (waker, clones) in [(&counted, 1), (&counted, 1), (&other, 1), (&counted, 2)] {
        assert!(Pin::new(&mut listener)
            .poll(&mut Context::from_waker(waker))
            .is_pending());
        assert_eq!(CLONES.load(Ordering::Relaxed), clones);
    }
    assert_eq!(event.notify(1), 1);
    assert!(is_notified(&mut listener));
}

#[cfg(all(panic = "unwind", not(target_family = "wasm")))]
#[test]
fn a_broadcast_finishes_committed_wakes_in_order() {
    use std::panic::{catch_unwind, AssertUnwindSafe};

    // Exercise both the inline queue and overflow, including a failure in either.
    for panic_at in [None, Some(0), Some(32)] {
        let event = Event::new();
        let wakes = Arc::new(Mutex::new(Vec::new()));
        let mut listeners = Vec::new();
        for i in 0..40 {
            let observed = wakes.clone();
            let waker = waker_fn(move || {
                observed.lock().unwrap().push(i);
                assert_ne!(Some(i), panic_at, "task cancelled");
            });
            let mut listener = event.listen();
            assert!(Pin::new(&mut listener)
                .poll(&mut Context::from_waker(&waker))
                .is_pending());
            listeners.push(listener);
        }
        let result = catch_unwind(AssertUnwindSafe(|| event.notify(usize::MAX)));
        match panic_at {
            Some(_) => assert!(result.is_err()),
            None => assert_eq!(result.unwrap(), 40),
        }
        assert_eq!(*wakes.lock().unwrap(), (0..40).collect::<Vec<_>>());
        assert!(listeners.iter_mut().all(is_notified));
    }
}
