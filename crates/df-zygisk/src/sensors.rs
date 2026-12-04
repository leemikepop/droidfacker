//! MEMS sensor micro-noise and strictly-monotonic timestamp jitter engine.
//!
//! Android delivers both Java `SensorManager` and NDK `ASensorEventQueue_getEvents` samples
//! over a `BitTube` socketpair via `libsensor.so` (`recv` / `recvfrom`), carrying packed
//! 104-byte `ASensorEvent` structs. Patching `libsensor.so`'s GOT for `recv`/`recvfrom`
//! injects realistic resting MEMS noise and microsecond timestamp jitter with zero inline
//! hooks and zero `libc.so` modifications.

use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

pub const ASENSOR_EVENT_SIZE: usize = 104;
pub const ASENSOR_EVENT_VERSION: i32 = 104;

// Android NDK sensor type constants (android/sensor.h)
pub const ASENSOR_TYPE_ACCELEROMETER: i32 = 1;
pub const ASENSOR_TYPE_MAGNETIC_FIELD: i32 = 2;
pub const ASENSOR_TYPE_GYROSCOPE: i32 = 4;
pub const ASENSOR_TYPE_GRAVITY: i32 = 9;
pub const ASENSOR_TYPE_LINEAR_ACCELERATION: i32 = 10;
pub const ASENSOR_TYPE_MAGNETIC_FIELD_UNCALIBRATED: i32 = 14;
pub const ASENSOR_TYPE_GYROSCOPE_UNCALIBRATED: i32 = 16;
pub const ASENSOR_TYPE_ACCELEROMETER_UNCALIBRATED: i32 = 35;

/// ABI-exact `struct ASensorEvent` (`sizeof == 104` on both `aarch64` and `x86_64`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ASensorEventRaw {
    pub version: i32,
    pub sensor: i32,
    pub sensor_type: i32,
    pub reserved0: i32,
    pub timestamp: i64,
    pub data: [f32; 16],
    pub flags: u32,
    pub reserved1: [i32; 3],
}

/// Lock-free PRNG and monotonic timestamp tracker for continuous MEMS sensor perturbation.
pub struct SensorNoiseEngine {
    rng_state: AtomicU64,
    // Last emitted timestamps per tracked sensor type slot (up to 64 distinct sensor type IDs).
    last_ts: [AtomicI64; 64],
}

impl SensorNoiseEngine {
    pub fn new(seed: u64) -> Self {
        let init_seed = if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        };
        Self {
            rng_state: AtomicU64::new(init_seed),
            last_ts: std::array::from_fn(|_| AtomicI64::new(0)),
        }
    }

    /// Lock-free xorshift64* PRNG step.
    #[inline]
    fn next_u64(&self) -> u64 {
        loop {
            let prev = self.rng_state.load(Ordering::Relaxed);
            let mut x = prev;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            let next = if x == 0 { 0x2545_F491_4F6C_DD1D } else { x };
            if self
                .rng_state
                .compare_exchange_weak(prev, next, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                return next.wrapping_mul(0x2545_F491_4F6C_DD1D);
            }
        }
    }

    /// Approximate standard normal N(0, 1) using Irwin-Hall (sum of 4 uniform [-1, 1] scaled by 0.866).
    #[inline]
    fn next_gaussian(&self) -> f32 {
        let mut acc = 0.0f32;
        for _ in 0..4 {
            // Convert top 24 bits into [-1.0, 1.0]
            let r = ((self.next_u64() >> 40) as f32) * (1.0 / 8_388_608.0) - 1.0;
            acc += r;
        }
        // Var(sum of 4 U[-1,1]) = 4 * (1/3) = 4/3 => std = sqrt(4/3) ≈ 1.1547
        acc * 0.866_025_4
    }

    /// Returns noise standard deviation for continuous 3-axis MEMS sensors, or `None` for non-MEMS types.
    #[inline]
    fn sigma_for_type(sensor_type: i32) -> Option<f32> {
        match sensor_type {
            ASENSOR_TYPE_ACCELEROMETER
            | ASENSOR_TYPE_LINEAR_ACCELERATION
            | ASENSOR_TYPE_ACCELEROMETER_UNCALIBRATED => Some(0.008), // m/s^2
            ASENSOR_TYPE_GYROSCOPE | ASENSOR_TYPE_GYROSCOPE_UNCALIBRATED => Some(0.0012), // rad/s
            ASENSOR_TYPE_MAGNETIC_FIELD | ASENSOR_TYPE_MAGNETIC_FIELD_UNCALIBRATED => Some(0.15), // uT
            ASENSOR_TYPE_GRAVITY => Some(0.003), // m/s^2
            _ => None,
        }
    }

    /// Applies realistic MEMS noise + strictly-monotonic microsecond timestamp jitter to one event.
    pub fn perturb_event(&self, ev: &mut ASensorEventRaw) -> bool {
        if ev.version != ASENSOR_EVENT_VERSION || ev.timestamp <= 0 {
            return false;
        }
        let Some(sigma) = Self::sigma_for_type(ev.sensor_type) else {
            return false;
        };

        // Perturb 3-axis vector (x, y, z)
        for val in ev.data.iter_mut().take(3) {
            if val.is_finite() {
                *val += self.next_gaussian() * sigma;
            }
        }

        // Apply realistic ±60 us timestamp jitter while strictly preserving monotonicity per sensor type
        let jitter_ns = ((self.next_u64() % 120_001) as i64) - 60_000;
        let slot = (ev.sensor_type as usize) & 63;
        let candidate = ev.timestamp.saturating_add(jitter_ns);
        loop {
            let prev = self.last_ts[slot].load(Ordering::Relaxed);
            let min_allowed = if prev > 0 { prev.saturating_add(1_000) } else { 1 };
            let next_ts = candidate.max(min_allowed);
            if self.last_ts[slot]
                .compare_exchange_weak(prev, next_ts, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                ev.timestamp = next_ts;
                break;
            }
        }
        true
    }
}

/// Perturbs all valid `ASensorEventRaw` structs in a raw byte buffer returned by `recv`/`recvfrom`.
/// Leaves non-sensor buffers completely untouched. Returns number of events perturbed.
pub fn perturb_sensor_buffer(buf: &mut [u8], engine: &SensorNoiseEngine) -> usize {
    if buf.len() < ASENSOR_EVENT_SIZE || !buf.len().is_multiple_of(ASENSOR_EVENT_SIZE) {
        return 0;
    }
    let count = buf.len() / ASENSOR_EVENT_SIZE;
    let mut modified = 0usize;
    for i in 0..count {
        let offset = i * ASENSOR_EVENT_SIZE;
        let slice = &mut buf[offset..offset + ASENSOR_EVENT_SIZE];
        let mut ev = ASensorEventRaw {
            version: 0,
            sensor: 0,
            sensor_type: 0,
            reserved0: 0,
            timestamp: 0,
            data: [0.0; 16],
            flags: 0,
            reserved1: [0; 3],
        };
        // SAFETY: ASensorEventRaw is #[repr(C)] POD with size == ASENSOR_EVENT_SIZE.
        unsafe {
            std::ptr::copy_nonoverlapping(
                slice.as_ptr(),
                (&mut ev as *mut ASensorEventRaw).cast::<u8>(),
                ASENSOR_EVENT_SIZE,
            );
        }
        if engine.perturb_event(&mut ev) {
            unsafe {
                std::ptr::copy_nonoverlapping(
                    (&ev as *const ASensorEventRaw).cast::<u8>(),
                    slice.as_mut_ptr(),
                    ASENSOR_EVENT_SIZE,
                );
            }
            modified += 1;
        }
    }
    modified
}

#[cfg(target_os = "android")]
pub mod hooks {
    use super::*;
    use std::ffi::{c_int, c_void};
    use std::ptr;
    use std::sync::atomic::{AtomicPtr, Ordering};
    use std::sync::OnceLock;

    static SENSOR_ENGINE: OnceLock<SensorNoiseEngine> = OnceLock::new();
    static ORIG_RECV: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
    static ORIG_RECVFROM: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

    pub fn init() {
        let pid = unsafe { libc::getpid() } as u64;
        let mut ts = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        let _ = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
        let seed = (pid << 32)
            ^ (ts.tv_nsec as u64)
            ^ ((ts.tv_sec as u64).wrapping_mul(0x9E37_79B9));
        let _ = SENSOR_ENGINE.set(SensorNoiseEngine::new(seed));
    }

    pub fn hook_recv_ptr() -> *mut c_void {
        hooked_sensor_recv as *mut c_void
    }
    pub fn orig_recv() -> &'static AtomicPtr<c_void> {
        &ORIG_RECV
    }
    pub fn hook_recvfrom_ptr() -> *mut c_void {
        hooked_sensor_recvfrom as *mut c_void
    }
    pub fn orig_recvfrom() -> &'static AtomicPtr<c_void> {
        &ORIG_RECVFROM
    }

    unsafe extern "C" fn hooked_sensor_recv(
        sockfd: c_int,
        buf: *mut c_void,
        len: libc::size_t,
        flags: c_int,
    ) -> libc::ssize_t {
        let orig_ptr = ORIG_RECV.load(Ordering::Acquire);
        let n = if !orig_ptr.is_null() {
            let orig: unsafe extern "C" fn(c_int, *mut c_void, libc::size_t, c_int) -> libc::ssize_t =
                std::mem::transmute(orig_ptr);
            orig(sockfd, buf, len, flags)
        } else {
            libc::recv(sockfd, buf, len, flags)
        };
        if n > 0 && !buf.is_null() {
            if let Some(engine) = SENSOR_ENGINE.get() {
                let slice = std::slice::from_raw_parts_mut(buf.cast::<u8>(), n as usize);
                let _ = perturb_sensor_buffer(slice, engine);
            }
        }
        n
    }

    unsafe extern "C" fn hooked_sensor_recvfrom(
        sockfd: c_int,
        buf: *mut c_void,
        len: libc::size_t,
        flags: c_int,
        src_addr: *mut libc::sockaddr,
        addrlen: *mut libc::socklen_t,
    ) -> libc::ssize_t {
        let orig_ptr = ORIG_RECVFROM.load(Ordering::Acquire);
        let n = if !orig_ptr.is_null() {
            let orig: unsafe extern "C" fn(
                c_int,
                *mut c_void,
                libc::size_t,
                c_int,
                *mut libc::sockaddr,
                *mut libc::socklen_t,
            ) -> libc::ssize_t = std::mem::transmute(orig_ptr);
            orig(sockfd, buf, len, flags, src_addr, addrlen)
        } else {
            libc::recvfrom(sockfd, buf, len, flags, src_addr, addrlen)
        };
        if n > 0 && !buf.is_null() {
            if let Some(engine) = SENSOR_ENGINE.get() {
                let slice = std::slice::from_raw_parts_mut(buf.cast::<u8>(), n as usize);
                let _ = perturb_sensor_buffer(slice, engine);
            }
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::mem::{offset_of, size_of};

    #[test]
    fn asensor_event_abi_matches_android_ndk() {
        assert_eq!(size_of::<ASensorEventRaw>(), ASENSOR_EVENT_SIZE);
        assert_eq!(offset_of!(ASensorEventRaw, version), 0);
        assert_eq!(offset_of!(ASensorEventRaw, sensor), 4);
        assert_eq!(offset_of!(ASensorEventRaw, sensor_type), 8);
        assert_eq!(offset_of!(ASensorEventRaw, timestamp), 16);
        assert_eq!(offset_of!(ASensorEventRaw, data), 24);
        assert_eq!(offset_of!(ASensorEventRaw, flags), 88);
    }

    #[test]
    fn accel_200_samples_have_realistic_variance_distinct_values_and_monotonic_jitter() {
        let engine = SensorNoiseEngine::new(0x1234_5678_9ABC_DEF0);
        let mut raw = vec![0u8; ASENSOR_EVENT_SIZE * 200];

        // Fill 200 identical emulator-like resting accelerometer samples (5 ms exact cadence)
        for i in 0..200 {
            let mut ev = ASensorEventRaw {
                version: ASENSOR_EVENT_VERSION,
                sensor: 1,
                sensor_type: ASENSOR_TYPE_ACCELEROMETER,
                reserved0: 0,
                timestamp: 10_000_000_000 + (i as i64) * 5_000_000,
                data: [0.0; 16],
                flags: 0,
                reserved1: [0; 3],
            };
            ev.data[0] = 0.0;
            ev.data[1] = 9.81;
            ev.data[2] = 0.0;
            unsafe {
                std::ptr::copy_nonoverlapping(
                    (&ev as *const ASensorEventRaw).cast::<u8>(),
                    raw.as_mut_ptr().add(i * ASENSOR_EVENT_SIZE),
                    ASENSOR_EVENT_SIZE,
                );
            }
        }

        let modified = perturb_sensor_buffer(&mut raw, &engine);
        assert_eq!(modified, 200);

        let mut distinct_tuples = BTreeSet::new();
        let mut distinct_deltas = BTreeSet::new();
        let mut prev_ts = 0i64;
        let mut mean = [0.0f64; 3];
        let mut m2 = [0.0f64; 3];

        for i in 0..200 {
            let mut ev = ASensorEventRaw {
                version: 0,
                sensor: 0,
                sensor_type: 0,
                reserved0: 0,
                timestamp: 0,
                data: [0.0; 16],
                flags: 0,
                reserved1: [0; 3],
            };
            unsafe {
                std::ptr::copy_nonoverlapping(
                    raw.as_ptr().add(i * ASENSOR_EVENT_SIZE),
                    (&mut ev as *mut ASensorEventRaw).cast::<u8>(),
                    ASENSOR_EVENT_SIZE,
                );
            }
            if i > 0 {
                assert!(ev.timestamp > prev_ts, "timestamps must stay strictly monotonic");
                distinct_deltas.insert(ev.timestamp - prev_ts);
            }
            prev_ts = ev.timestamp;
            distinct_tuples.insert((
                ev.data[0].to_bits(),
                ev.data[1].to_bits(),
                ev.data[2].to_bits(),
            ));

            // Welford online variance
            let k = (i + 1) as f64;
            for axis in 0..3 {
                let x = ev.data[axis] as f64;
                let delta = x - mean[axis];
                mean[axis] += delta / k;
                m2[axis] += delta * (x - mean[axis]);
            }
        }

        assert!(distinct_tuples.len() >= 195);
        assert!(distinct_deltas.len() >= 100);
        assert!((mean[1] - 9.81).abs() < 0.01);
        for (axis, m2_val) in m2.iter().enumerate() {
            let var = m2_val / 199.0;
            assert!(var > 1e-6 && var < 1e-2, "axis {axis} variance out of realistic MEMS range: {var}");
        }
    }

    #[test]
    fn non_sensor_payload_is_left_untouched() {
        let engine = SensorNoiseEngine::new(42);
        let mut payload = vec![0x5Au8; 104];
        let orig = payload.clone();
        assert_eq!(perturb_sensor_buffer(&mut payload, &engine), 0);
        assert_eq!(payload, orig);

        let mut odd = vec![0x11u8; 77];
        assert_eq!(perturb_sensor_buffer(&mut odd, &engine), 0);
    }
}
