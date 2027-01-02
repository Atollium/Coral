use std::time::Duration;

use rustix::time::{clock_gettime, ClockId};

pub fn since_boot() -> Duration {
    let time = clock_gettime(ClockId::Boottime);
    Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
}
