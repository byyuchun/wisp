# ✦ Wisp

### A tiny Lisp that lets you watch an idea become a program.

Wisp is a small Lisp written in Rust and compiled to WebAssembly. It has proper tail calls, lexical closures, function style macros, a tiny standard library, and errors that point to the exact source span. Its browser playground lets you step through evaluation while the environment and call stack stay visible.

[![Try the playground](https://img.shields.io/badge/try-live_playground-a890ff?style=flat-square&labelColor=141a27)](https://byyuchun.github.io/wisp/) [![CI](https://github.com/byyuchun/wisp/actions/workflows/ci.yml/badge.svg)](https://github.com/byyuchun/wisp/actions/workflows/ci.yml) [![License: MIT](https://img.shields.io/badge/license-MIT-6ce8bd?style=flat-square&labelColor=141a27)](LICENSE)

![Wisp playground](docs/playground.svg)

## Try it in under a minute

Open the [live playground](https://byyuchun.github.io/wisp/), press **Run**, then use **← / →** in the trace panel. Or run Wisp locally:

```sh
git clone https://github.com/byyuchun/wisp.git
cd wisp
cargo run --release
```

Paste this into the REPL:

```lisp
(define (make-adder n) (lambda (x) (+ n x)))
(define add-seven (make-adder 7))
(add-seven 5) ; => 12
```

## Why Wisp?

- **Tail calls that scale.** The evaluator turns tail position into a loop, so recursive programs do not consume the native stack.
- **Macros without a second language.** A macro receives syntax values and returns syntax. `defmacro` is implemented with the same evaluator you use for functions.
- **Errors you can act on.** Parse and runtime failures carry line and column information, including undefined names and malformed forms.
- **A runtime you can see.** The playground records each expression, visible binding, and call stack frame as it runs. Output is captured and shown beside the source.
- **One small standard library.** Arithmetic, comparisons, booleans, lists, strings, `print`, `let`, `if`, `begin`, `set!`, closures, and macros cover the language's core experiments.

## Build the playground

The native interpreter has no JavaScript dependency. For the browser bundle, install Rust and the `wasm-bindgen` CLI, then run:

```sh
cargo install wasm-bindgen-cli --version 0.2.130
./scripts/build-web.sh
python3 -m http.server 8080 --directory dist
```

Open `http://localhost:8080`. The same command is used by GitHub Actions to build and deploy Pages.

## Project map

| Path | Purpose |
| --- | --- |
| `src/parser.rs` | Lexer, reader, source spans, parse errors |
| `src/eval.rs` | Evaluator, special forms, macros, trace events |
| `src/value.rs` | Values, environments, native standard library |
| `src/main.rs` | Native REPL |
| `web/` | Zero dependency playground UI |
| `.github/workflows/ci.yml` | Tests, lints, WASM build, Pages deploy |

## Contributing

```sh
cargo fmt --all
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
```

Wisp is MIT licensed. See [LICENSE](LICENSE).
