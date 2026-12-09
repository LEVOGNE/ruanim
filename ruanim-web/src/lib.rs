//! WebAssembly exports for the RuAnim core, without bindgen.
//!
//! The host creates a [`Bridge`] with `ruanim_new`, copies a JSON command line into memory from
//! `ruanim_buffer`, runs it with `ruanim_run` and reads the answer at `ruanim_output`. The frame
//! loop needs no JSON: `ruanim_frame`, `ruanim_scroll` and `ruanim_values` read numbers directly.
#![deny(unsafe_op_in_unsafe_fn)]

use ruanim::prelude::{Command, Remote, World};
use ruanim::scroll::{Dimensions, Options};
use std::ptr;

/// One world plus the text of its last answer, owned by the host through a pointer.
#[derive(Debug)]
pub struct Bridge {
    world: World,
    output: String,
}

impl Bridge {
    /// A world for a root scroll area of the given window and content size, `None` on
    /// non-finite sizes.
    pub fn new(width: f64, height: f64, scroll_width: f64, scroll_height: f64) -> Option<Bridge> {
        let page = Dimensions::new(width, height, scroll_width, scroll_height);
        World::new(Options::default(), page, 0.0)
            .ok()
            .map(|world| Bridge {
                world,
                output: String::new(),
            })
    }

    /// Runs one JSON command line and keeps the answer; returns its length in bytes.
    pub fn run(&mut self, line: &str) -> usize {
        self.output = Remote::run(&mut self.world, line);
        self.output.len()
    }

    /// Keeps the JSON state snapshot as answer and drains the events; returns its length.
    pub fn read(&mut self) -> usize {
        self.output = Remote::read(&mut self.world);
        self.output.len()
    }

    /// Advances to the host time in milliseconds; answers whether another frame is needed.
    pub fn frame(&mut self, time: f64) -> bool {
        self.world.dispatch(Command::Frame(time));
        self.world.needs_frame()
    }

    /// The last answer.
    pub fn output(&self) -> &str {
        &self.output
    }

    /// All lane values.
    pub fn values(&self) -> &[f64] {
        self.world.values()
    }

    /// The root scroll position.
    pub fn scroll(&self) -> f64 {
        self.world.root().scroll()
    }

    /// Creates a bridge; null on non-finite sizes. Free it with `ruanim_free`.
    #[unsafe(no_mangle)]
    pub extern "C" fn ruanim_new(
        width: f64,
        height: f64,
        scroll_width: f64,
        scroll_height: f64,
    ) -> *mut Bridge {
        Bridge::new(width, height, scroll_width, scroll_height)
            .map_or(ptr::null_mut(), |bridge| Box::into_raw(Box::new(bridge)))
    }

    /// Frees a bridge.
    ///
    /// # Safety
    /// `bridge` is null or came from `ruanim_new` and is not used again.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn ruanim_free(bridge: *mut Bridge) {
        if !bridge.is_null() {
            drop(unsafe { Box::from_raw(bridge) });
        }
    }

    /// Reserves `len` zeroed bytes for the host to write a command line into.
    #[unsafe(no_mangle)]
    pub extern "C" fn ruanim_buffer(len: usize) -> *mut u8 {
        Box::into_raw(vec![0_u8; len].into_boxed_slice()).cast::<u8>()
    }

    /// Releases bytes from `ruanim_buffer`.
    ///
    /// # Safety
    /// `buffer` is null or came from `ruanim_buffer(len)` with the same `len` and is not used
    /// again.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn ruanim_release(buffer: *mut u8, len: usize) {
        if !buffer.is_null() {
            drop(unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(buffer, len)) });
        }
    }

    /// Runs the command line in `line[..len]`; returns the answer length, 0 for a null bridge.
    /// Bytes that are not UTF-8 are answered as malformed JSON.
    ///
    /// # Safety
    /// `bridge` is null or live from `ruanim_new`; `line` is null or valid for `len` bytes.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn ruanim_run(bridge: *mut Bridge, line: *const u8, len: usize) -> usize {
        let Some(bridge) = (unsafe { bridge.as_mut() }) else {
            return 0;
        };
        let bytes = if line.is_null() {
            &[][..]
        } else {
            unsafe { std::slice::from_raw_parts(line, len) }
        };
        bridge.run(std::str::from_utf8(bytes).unwrap_or(""))
    }

    /// Stores the state snapshot as answer; returns its length, 0 for a null bridge.
    ///
    /// # Safety
    /// `bridge` is null or live from `ruanim_new`.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn ruanim_read(bridge: *mut Bridge) -> usize {
        unsafe { bridge.as_mut() }.map_or(0, Bridge::read)
    }

    /// Advances to `time`; returns 1 while frames are needed, 0 at rest or for a null bridge.
    ///
    /// # Safety
    /// `bridge` is null or live from `ruanim_new`.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn ruanim_frame(bridge: *mut Bridge, time: f64) -> u32 {
        unsafe { bridge.as_mut() }.map_or(0, |bridge| u32::from(bridge.frame(time)))
    }

    /// Start of the last answer, valid until the next call on this bridge.
    ///
    /// # Safety
    /// `bridge` is null or live from `ruanim_new`.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn ruanim_output(bridge: *const Bridge) -> *const u8 {
        unsafe { bridge.as_ref() }.map_or(ptr::null(), |bridge| bridge.output.as_ptr())
    }

    /// Start of the lane values, valid until the next call on this bridge.
    ///
    /// # Safety
    /// `bridge` is null or live from `ruanim_new`.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn ruanim_values(bridge: *const Bridge) -> *const f64 {
        unsafe { bridge.as_ref() }.map_or(ptr::null(), |bridge| bridge.values().as_ptr())
    }

    /// Number of lane values.
    ///
    /// # Safety
    /// `bridge` is null or live from `ruanim_new`.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn ruanim_values_len(bridge: *const Bridge) -> usize {
        unsafe { bridge.as_ref() }.map_or(0, |bridge| bridge.values().len())
    }

    /// The root scroll position, NaN for a null bridge.
    ///
    /// # Safety
    /// `bridge` is null or live from `ruanim_new`.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn ruanim_scroll(bridge: *const Bridge) -> f64 {
        unsafe { bridge.as_ref() }.map_or(f64::NAN, Bridge::scroll)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Host {
        bridge: *mut Bridge,
    }

    impl Host {
        fn new() -> Host {
            let bridge = Bridge::ruanim_new(800.0, 600.0, 800.0, 3000.0);
            assert!(!bridge.is_null());
            Host { bridge }
        }

        fn send(&mut self, bytes: &[u8]) -> String {
            let buffer = Bridge::ruanim_buffer(bytes.len());
            unsafe { std::slice::from_raw_parts_mut(buffer, bytes.len()) }.copy_from_slice(bytes);
            let len = unsafe { Bridge::ruanim_run(self.bridge, buffer, bytes.len()) };
            unsafe { Bridge::ruanim_release(buffer, bytes.len()) };
            self.answer(len)
        }

        fn answer(&self, len: usize) -> String {
            let start = unsafe { Bridge::ruanim_output(self.bridge) };
            String::from_utf8(unsafe { std::slice::from_raw_parts(start, len) }.to_vec())
                .expect("UTF-8")
        }

        fn values(&self) -> Vec<f64> {
            let len = unsafe { Bridge::ruanim_values_len(self.bridge) };
            let start = unsafe { Bridge::ruanim_values(self.bridge) };
            unsafe { std::slice::from_raw_parts(start, len) }.to_vec()
        }
    }

    impl Drop for Host {
        fn drop(&mut self) {
            unsafe { Bridge::ruanim_free(self.bridge) };
        }
    }

    #[test]
    fn exports_drive_a_world_like_the_host() {
        let mut host = Host::new();
        assert_eq!(
            host.send(b"{\"command\":\"scroll.to\",\"value\":1000}"),
            "{\"ok\":true}"
        );
        assert_eq!(
            host.send(
                b"{\"command\":\"lane.add\",\"kind\":\"vector\",\"width\":2,\"start\":[5,6]}"
            ),
            "{\"ok\":true,\"handle\":\"4294967296\"}"
        );
        let mut time = 0.0;
        while unsafe { Bridge::ruanim_frame(host.bridge, time) } == 1 && time < 5000.0 {
            time += 1000.0 / 60.0;
        }
        assert!(time < 5000.0);
        assert_eq!(unsafe { Bridge::ruanim_scroll(host.bridge) }, 1000.0);
        assert_eq!(host.values(), [5.0, 6.0, 0.0, 0.0]);
        let len = unsafe { Bridge::ruanim_read(host.bridge) };
        let state = host.answer(len);
        assert!(state.starts_with("{\"clock_ms\":"), "{state}");
        assert!(state.contains("\"needs_frame\":false"), "{state}");
    }

    #[test]
    fn null_and_broken_inputs_stay_harmless() {
        let none = ptr::null_mut::<Bridge>();
        unsafe {
            assert_eq!(Bridge::ruanim_run(none, ptr::null(), 5), 0);
            assert_eq!(Bridge::ruanim_read(none), 0);
            assert_eq!(Bridge::ruanim_frame(none, 1.0), 0);
            assert!(Bridge::ruanim_output(none).is_null());
            assert!(Bridge::ruanim_values(none).is_null());
            assert_eq!(Bridge::ruanim_values_len(none), 0);
            assert!(Bridge::ruanim_scroll(none).is_nan());
            Bridge::ruanim_free(none);
            Bridge::ruanim_release(ptr::null_mut(), 3);
        }
        assert!(Bridge::ruanim_new(f64::NAN, 600.0, 800.0, 3000.0).is_null());
        let empty = Bridge::ruanim_buffer(0);
        assert!(!empty.is_null());
        unsafe { Bridge::ruanim_release(empty, 0) };
        let mut host = Host::new();
        let malformed = "{\"ok\":false,\"error\":\"malformed json\"}";
        assert_eq!(host.send(b"{\"command\":\"\xff\"}"), malformed);
        assert_eq!(host.send(b""), malformed);
        let len = unsafe { Bridge::ruanim_run(host.bridge, ptr::null(), 0) };
        assert_eq!(host.answer(len), malformed);
    }

    #[test]
    fn fuzz_bytes_through_the_exports() {
        const LINES: [&[u8]; 4] = [
            b"{\"command\":\"scroll.to\",\"value\":700}",
            b"{\"command\":\"lane.add\",\"start\":1}",
            b"{\"command\":\"world.frame\",\"time\":16}",
            b"{\"command\":\"lane.set\",\"lane\":\"4294967296\",\"value\":[1,2]}",
        ];
        let rounds = if cfg!(miri) { 20 } else { 2_000 };
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut host = Host::new();
        for round in 0..rounds {
            let mut bytes = LINES[(next() % 4) as usize].to_vec();
            for _ in 0..next() % 4 {
                let at = (next() % bytes.len() as u64) as usize;
                bytes[at] = (next() % 256) as u8;
            }
            let answer = host.send(&bytes);
            assert!(answer.starts_with("{\"ok\":"), "{answer}");
            unsafe { Bridge::ruanim_frame(host.bridge, f64::from(round) * 16.0) };
            assert!(host.values().iter().all(|value| value.is_finite()));
        }
    }
}
