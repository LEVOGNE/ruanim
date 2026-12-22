# ruanim-mcp

A Model Context Protocol (MCP) server for the [RuAnim](https://crates.io/crates/ruanim) animation core. AI agents design motion with it: they send commands, advance time, read the numbers, simulate until rest and export a clip as CSS or Web Animations code.

The server speaks JSON-RPC 2.0 over stdio, one message per line (protocol versions `2025-06-18`, `2025-03-26` and `2024-11-05`). It has no dependencies besides the RuAnim core and no `unsafe` code.

## Install

```sh
cargo install ruanim-mcp
```

```json
{ "mcpServers": { "ruanim": { "command": "ruanim-mcp" } } }
```

From a checkout of the repository, `"command": "cargo", "args": ["run", "-q", "-p", "ruanim-mcp"]` works without installing.

RuAnim is also listed in the [Glama MCP directory](https://glama.ai/mcp/servers/LEVOGNE/ruanim). There you can browse its tools, check its quality score and try it with the [MCP Inspector](https://glama.ai/mcp/inspector) before installing it.

## Worlds

The server holds up to 16 named worlds. At start there is one, `main`. Every tool takes an optional field `world` with the name of the world to work on (default `main`); a name has 1 to 32 letters, digits, `-`, `_` or `.`. The tool `reset` replaces a world with a fresh one or creates a new one. Each world has its own clock, lanes, clips and events, and a fresh world has a page of 1280 by 800 pixels with a scroll height of 10000.

A malformed or unknown `world`, or a seventeenth world, is answered with a JSON-RPC error with code `-32602` (invalid params), so the call never runs on the wrong world. Errors of the command itself (a missing field, an unknown clip) come back as a tool result with `isError: true`.

## Tools

| Tool | Does |
| --- | --- |
| `send` | runs one text command; the arguments are the command object |
| `describe` | lists the fields, types and defaults of one command (`command`) or of all, from the same table `send` reads |
| `frame` | advances `count` frames of 1000/60 ms (1 to 36000, default 1) and returns the state |
| `read` | returns the state and drains the events |
| `simulate` | runs frames until rest or until `ms` have passed (default 10000), sampling every `every` frames, and returns the samples and the state |
| `export` | writes a sealed clip (`clip`) as `css`, `waapi` or `table` (`format`, default `css`) from `samples` equal steps (1 to 4096, default 20) |
| `reset` | replaces the world named by `world` with a fresh one, or creates it, and answers the names of all worlds |

The arguments of each tool, as they go into `tools/call`:

```text
send       {"command":"scroll.to","value":1000}
           -> {"ok":true}
send       {"world":"menu","command":"lane.add","start":0}
           -> {"ok":true,"handle":"4294967296"}
describe   {"command":"world.speed"}
           -> {"ok":true,"commands":[{"command":"world.speed","fields":[{"name":"value","type":"number","required":true,"example":1}]}]}
frame      {"count":30}
           -> {"clock_ms":500,"needs_frame":true,"scroll":{"value":…},"values":[…],"changed":[…],"events":[…]}
read       {}
           -> the same state, the events drained
simulate   {"ms":2000,"every":10}
           -> {"frames":…,"rested":true,"samples":[{"time":…,"scroll":…,"values":[…]}],"state":{…}}
export     {"clip":"4294967296","format":"waapi","samples":10}
           -> {"clip":"4294967296","tracks":[{"lane":…,"channel":0,"property":"--ruanim-…","keyframes":[…],"options":{…}}]}
reset      {"world":"menu"}
           -> {"ok":true,"world":"menu","worlds":["main","menu"]}
```

The field `world` belongs to the server: `send` takes it out before the command reaches the core, and no core command has a field of that name.

### send

`send` passes its arguments to `Remote::run` of the core. `"command"` names the command as `area.verb`, the other fields are its values. Handles travel as decimal strings. All commands and their fields are listed by `describe` and in the [RuAnim README](https://crates.io/crates/ruanim#text-commands).

### describe

Each field has `name`, `type`, `required`, `example` and, when it may be left out, `default` (`null` means: not set). The types are `number`, `integer`, `flag`, `text`, `handle`, `list`, `object` and `any`. `send` reads its fields through the same table, so the description and the reading cannot drift apart.

### export

`export` samples one iteration of a sealed clip through the same path playback uses, so the values equal, bit for bit, what a played clip writes at those times.

| Format | Output |
| --- | --- |
| `css` | per strand an `@property`, an `@keyframes` with the easing as `linear()` and a class rule with the animation timing |
| `waapi` | JSON with `keyframes` and `options` per strand for `Element.animate`; `"iterations": "Infinity"` means endless |
| `table` | tab separated, one header line, then the offset and one column per lane channel |

Each lane channel is the custom property `--ruanim-<lane>-<channel>`. Clips with a gap between repeats and open clips cannot be exported.

## A full round

An agent that designs a fade in a world of its own:

```text
reset      {"world":"fade"}
send       {"world":"fade","command":"lane.add","start":0}
send       {"world":"fade","command":"clip.create","tracks":[{"lanes":["4294967296"],"to":1,"duration":400,"easing":"outQuad"}]}
simulate   {"world":"fade"}
export     {"world":"fade","clip":"4294967296","format":"css"}
reset      {"world":"fade"}
```

## License

Licensed under either of Apache License, Version 2.0 or MIT license, at your option.
