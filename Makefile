# Muertris: the gates of DESIGN.md section 10, with the toolchain rust-toolchain.toml names (through rustup,
# whatever cargo is first on PATH).
#
#   make test    native tests of every crate (the app with RecHost)
#   make wasm    app.wasm in release, held under 512 KiB
#   make sim     host-sim over every script in tools/host-sim/scripts/ (logs and pictures in build/sim/)
#   make pack    dist/muertris/: app.wasm, icon.ico, package.yaml
#   make check   all of it, in DESIGN.md's order: fmt, clippy, test, wasm, sim, pack
#
# Installing is the owner's: copy dist/muertris/ into the device's grimoire/packages/import/ with Developer mode
# on (docs/DEVICE-TEST.md).

TOOLCHAIN := $(shell sed -n 's/^channel = "\(.*\)"$$/\1/p' rust-toolchain.toml)
CARGO_BIN := $(shell rustup which --toolchain $(TOOLCHAIN) cargo 2>/dev/null)
ifneq ($(CARGO_BIN),)
export PATH := $(dir $(CARGO_BIN)):$(PATH)
endif

CARGO ?= cargo
WASM := target/wasm32-unknown-unknown/release/game_app.wasm
WASM_MAX := 524288
SCRIPTS := $(sort $(wildcard tools/host-sim/scripts/*.txt))

.PHONY: check fmt fmt-check clippy test wasm sim pack clean-sim toolchain

check: toolchain fmt-check clippy test wasm sim pack
	@echo "check: all gates passed"

toolchain:
	@test -n "$(CARGO_BIN)" || { echo "make: rustup has no toolchain $(TOOLCHAIN): rustup toolchain install $(TOOLCHAIN) --target wasm32-unknown-unknown" >&2; exit 1; }
	@$(CARGO) --version

fmt:
	$(CARGO) fmt --all

fmt-check:
	$(CARGO) fmt --all --check

clippy:
	$(CARGO) clippy --workspace --all-targets -- -D warnings

test:
	$(CARGO) test --workspace

wasm:
	$(CARGO) build -p game-app --release --target wasm32-unknown-unknown
	@size=$$(wc -c < $(WASM) | tr -d ' '); \
	if [ $$size -ge $(WASM_MAX) ]; then echo "wasm: $(WASM) is $$size bytes, over 512 KiB" >&2; exit 1; fi; \
	echo "wasm: $(WASM) $$size bytes (limit $(WASM_MAX))"

sim: wasm
	@mkdir -p build/sim
	@test -n "$(SCRIPTS)" || { echo "sim: no scripts in tools/host-sim/scripts/" >&2; exit 1; }
	@for s in $(SCRIPTS); do \
		name=$$(basename $$s .txt); mkdir -p build/sim/$$name; \
		echo "sim: $$s"; \
		$(CARGO) run -q -p host-sim --release -- run $(WASM) $$s --out build/sim/$$name/ > build/sim/$$name.log 2>&1 \
			|| { tail -20 build/sim/$$name.log >&2; echo "sim: $$s failed (build/sim/$$name.log)" >&2; exit 1; }; \
	done
	@echo "sim: $(words $(SCRIPTS)) scripts passed"

pack: wasm
	$(CARGO) run -q -p pack --release -- --wasm $(WASM) --out dist
	@ls -l dist/muertris/

clean-sim:
	rm -rf build/sim
