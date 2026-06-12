# urtext-web — local helpers.
#   make build     build the wasm and assemble demo.html
#   make preview   open demo.html in the Windows browser (from WSL)
#   make clean     remove the built page and target dir

CURDIR := $(shell pwd)

.PHONY: build preview clean

build:
	cargo build --release --target wasm32-unknown-unknown
	python3 build.py

preview:
	@test -f demo.html || $(MAKE) build
	@echo "opening demo.html ..."
	-@explorer.exe "$$(wslpath -w $(CURDIR)/demo.html)"

clean:
	rm -f demo.html
	cargo clean
