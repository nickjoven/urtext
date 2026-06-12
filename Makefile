# urtext — top-level helpers.
#   make test      run the crate test suite
#   make preview   build and open the wasm demo (delegates to web/)

.PHONY: test preview

test:
	cargo test

preview:
	$(MAKE) -C web preview
