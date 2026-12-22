# ruanim-web

WebAssembly exports for the [RuAnim](https://crates.io/crates/ruanim) animation core, without bindgen, generated glue or outside code. The browser sends JSON text commands and frame times in and reads numbers back.

This crate is the only place in RuAnim with `unsafe`, limited to pointers and memory, and checked with Miri (`-Zmiri-strict-provenance`).

## Build

```sh
cargo build --profile wasm -p ruanim-web --target wasm32-unknown-unknown
```

The module lands in `target/wasm32-unknown-unknown/wasm/ruanim_web.wasm`. The `wasm` profile builds on `release` and adds `opt-level = "z"`, `lto = true`, `codegen-units = 1` and `panic = "abort"`; the shared `release` profile stays as it is.

## Use

```js
const { instance } = await WebAssembly.instantiateStreaming(fetch("ruanim_web.wasm"));
const e = instance.exports;
const world = e.ruanim_new(innerWidth, innerHeight, innerWidth, document.body.scrollHeight);
const send = (command) => {
  const bytes = new TextEncoder().encode(JSON.stringify(command));
  const at = e.ruanim_buffer(bytes.length);
  new Uint8Array(e.memory.buffer, at, bytes.length).set(bytes);
  const length = e.ruanim_run(world, at, bytes.length);
  e.ruanim_release(at, bytes.length);
  return JSON.parse(new TextDecoder().decode(new Uint8Array(e.memory.buffer, e.ruanim_output(world), length)));
};
send({ command: "scroll.to", value: 1000 });
const loop = (time) => {
  const moving = e.ruanim_frame(world, time);
  scrollTo(0, e.ruanim_scroll(world));
  if (moving) requestAnimationFrame(loop);
};
requestAnimationFrame(loop);
```

The text commands are the same as in the core; see [Text commands](https://crates.io/crates/ruanim#text-commands) in the RuAnim README.

## Exports

| Export | Does |
| --- | --- |
| `ruanim_new(width, height, scroll_width, scroll_height)` | creates a world, null on non-finite sizes |
| `ruanim_free(world)` | frees it |
| `ruanim_buffer(len)`, `ruanim_release(at, len)` | memory for a command line |
| `ruanim_run(world, at, len)` | runs a text command, returns the answer length |
| `ruanim_read(world)` | stores the state as answer, returns its length |
| `ruanim_output(world)` | start of the last answer |
| `ruanim_frame(world, time)` | advances to `time` ms, returns 1 while frames are needed |
| `ruanim_scroll(world)` | root scroll position |
| `ruanim_values(world)`, `ruanim_values_len(world)` | lane values as `f64`, without copying |

## Features

`ruanim-web` passes the features `scroll`, `tween`, `drag` and `form` on to the core; all four are on by default, and `remote` is always on. A host that only wants smooth scroll builds with `scroll` alone:

```sh
cargo build --profile wasm -p ruanim-web --target wasm32-unknown-unknown --no-default-features --features scroll
```

## Size

Module size, measured on 2026-12-10: 581,362 bytes (581.4 KB) with `--profile wasm`, 301,937 bytes (301.9 KB) with `--profile wasm --no-default-features --features scroll`.

The target size of the scroll build is at most 310,000 bytes.

## Check

```sh
cargo test -p ruanim-web
MIRIFLAGS="-Zmiri-deterministic-floats" cargo +nightly miri test -p ruanim-web
```

## License

Licensed under either of Apache License, Version 2.0 or MIT license, at your option.
