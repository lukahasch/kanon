use std::sync::{Arc, Mutex};

use subsecond::{HotFn, HotFunction};

pub fn on_change<F, M>(mut func: HotFn<(), M, F>) -> !
where
    F: HotFunction<(), M>,
{
    dioxus_devtools::connect_subsecond();
    let state = Arc::new(Mutex::new(false));
    let check = state.clone();
    subsecond::register_handler(Arc::new(move || *state.lock().unwrap() = true));
    loop {
        func.call(());
        while !*check.lock().unwrap() {
            std::thread::yield_now();
        }
        *check.lock().unwrap() = false;
    }
}
