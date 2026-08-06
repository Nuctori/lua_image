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
CPATH_SEP := ;
else ifneq (,$(findstring MINGW,$(UNAME_S)))
# MSYS2/MinGW environments: uname reports MINGW64_NT-* / MSYS_NT-*.
CARGO_TOOLCHAIN := +stable-x86_64-pc-windows-gnu
CARGO_ARTIFACT := target/release/lua_image.dll
MODULE := target/release/lua_image.dll
CPATH_SEP := ;
else ifneq (,$(findstring MSYS,$(UNAME_S)))
CARGO_TOOLCHAIN := +stable-x86_64-pc-windows-gnu
CARGO_ARTIFACT := target/release/lua_image.dll
MODULE := target/release/lua_image.dll
CPATH_SEP := ;
else ifneq (,$(findstring Darwin,$(UNAME_S)))
CARGO_TOOLCHAIN :=
CARGO_ARTIFACT := target/release/liblua_image.dylib
MODULE := target/release/lua_image.so
CPATH_SEP := :
else
CARGO_TOOLCHAIN :=
CARGO_ARTIFACT := target/release/liblua_image.so
MODULE := target/release/lua_image.so
CPATH_SEP := :
endif

.PHONY: all build test test-rust fixtures clean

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
	# ';;' expands to Lua's default cpath so other modules stay visible.
	LUA_CPATH='target/release/?.dll$(CPATH_SEP)target/release/?.so$(CPATH_SEP)$(CPATH_SEP)' \
	  $(LUA_BIN) tests/test.lua

test-rust: build
	$(CARGO) $(CARGO_TOOLCHAIN) test

clean:
	$(CARGO) $(CARGO_TOOLCHAIN) clean
	rm -f tests/fixture.png tests/fixture.jpg tests/fixture.gif tests/fixture.webp
