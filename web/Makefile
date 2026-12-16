# urtext-web — local helpers.
#   make build     build the wasm and assemble demo.html
#   make preview   open demo.html in the Windows browser (from WSL)
#   make clean     remove the built page and target dir

CURDIR := $(shell pwd)

# rustc bakes absolute source paths into panic messages, and the wasm ends up
# base64-embedded in a committed, published page. Map the two roots that are
# machine-specific (this checkout, the cargo home) to fixed names, so the
# output names no machine. It is still not identical from one checkout
# location to another (the compiler orders functions by hashes that include
# the build path), only free of readable paths.
REPO_ROOT  := $(abspath $(CURDIR)/..)
CARGO_HOME ?= $(HOME)/.cargo
REMAP      := --remap-path-prefix=$(REPO_ROOT)=urtext --remap-path-prefix=$(CARGO_HOME)=cargo

.PHONY: build preview clean

build:
	RUSTFLAGS="$(RUSTFLAGS) $(REMAP)" cargo build --release --target wasm32-unknown-unknown
	python3 build.py

preview:
	@test -f demo.html || $(MAKE) build
	@echo "opening demo.html ..."
	-@explorer.exe "$$(wslpath -w $(CURDIR)/demo.html)"

clean:
	rm -f demo.html
	cargo clean
