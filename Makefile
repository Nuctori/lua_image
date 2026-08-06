# lua_image — Lua bindings for the Rust `image` crate.
#
# Build/test conventions follow lua-stb: a portable Makefile with `make test`
# running the Lua suite. The heavy lifting is cargo; this Makefile picks the
# right Rust toolchain per platform and exposes the module as
# `target/release/lua_image.{dll,so}` (Lua's require name).
#
# On Windows the module links the MinGW-built system Lua, so the GNU Rust
# toolchain is required (`rustup toolchain install stable-x86_64-pc-windows-gnu`).

LUA_BIN ?= lua5.4
CARGO ?= cargo

UNAME_S := $(shell uname -s 2>/dev/null)
ifeq ($(OS),Windows_NT)
CARGO_TOOLCHAIN := +stable-x86_64-pc-windows-gnu
CARGO_ARTIFACT := target/release/lua_image.dll
MODULE := target/release/lua_image.dll
else ifneq (,$(findstring MINGW,$(UNAME_S)))
# MSYS2/MinGW environments: uname reports MINGW64_NT-* / MSYS_NT-*.
CARGO_TOOLCHAIN := +stable-x86_64-pc-windows-gnu
CARGO_ARTIFACT := target/release/lua_image.dll
MODULE := target/release/lua_image.dll
else ifneq (,$(findstring MSYS,$(UNAME_S)))
CARGO_TOOLCHAIN := +stable-x86_64-pc-windows-gnu
CARGO_ARTIFACT := target/release/lua_image.dll
MODULE := target/release/lua_image.dll
else ifneq (,$(findstring Darwin,$(UNAME_S)))
CARGO_TOOLCHAIN :=
CARGO_ARTIFACT := target/release/liblua_image.dylib
MODULE := target/release/lua_image.so
else
CARGO_TOOLCHAIN :=
CARGO_ARTIFACT := target/release/liblua_image.so
MODULE := target/release/lua_image.so
endif

.PHONY: all build test test-rust mutants fixtures clean

all: build

build: $(MODULE)

# cargo names cdylibs liblua_image.{so,dylib} on Unix; Lua looks for
# lua_image.so, so expose a symlink with the require name.
$(MODULE): src/lib.rs Cargo.toml examples/gen_fixtures.rs
	$(CARGO) $(CARGO_TOOLCHAIN) build --release
	@if [ "$(MODULE)" != "$(CARGO_ARTIFACT)" ]; then \
	  ln -sf $(notdir $(CARGO_ARTIFACT)) $(MODULE); \
	fi

fixtures:
	$(CARGO) $(CARGO_TOOLCHAIN) run --release --example gen_fixtures

test: build fixtures
	# package.config:sub(3,3) is Lua's path separator (; on Windows, :
	# elsewhere), so this works regardless of how the Lua build was
	# configured; the default cpath stays available.
	$(LUA_BIN) -e 'local s = package.config:sub(3,3); package.cpath = "target/release/?.dll" .. s .. "target/release/?.so" .. s .. package.cpath' tests/test.lua

test-rust: build
	$(CARGO) $(CARGO_TOOLCHAIN) test

# Mutation testing: injects code mutants and re-runs the whole Lua suite
# through tests/lua_tests.rs. Surviving mutants are real coverage gaps.
# Install once with: cargo install cargo-mutants
mutants:
	$(CARGO) $(CARGO_TOOLCHAIN) mutants --file src/lib.rs --no-shuffle

clean:
	$(CARGO) $(CARGO_TOOLCHAIN) clean
	rm -f tests/fixture.png tests/fixture.jpg tests/fixture.gif \
	  tests/fixture.webp tests/fixture-luma.png tests/fixture-rgb.png \
	  tests/fixture-odd.png tests/fixture-tiny.png tests/fixture-wide.png \
	  tests/fixture-16.png
