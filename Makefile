# Muertris: the gates of DESIGN.md section 10, with the toolchain rust-toolchain.toml names (through rustup,
# whatever cargo is first on PATH).
#
#   make test    native tests of every crate (the app with RecHost)
#   make wasm    app.wasm in release, held under 512 KiB
#   make sim     host-sim over every script in tools/host-sim/scripts/ (logs and pictures in build/sim/)
#   make pack    dist/muertris/: app.wasm, icon.ico, package.yaml
#   make scripts write the play scripts again (race, climb, dig, trial, finish, well...) after a change to the app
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
# The body sizes of DESIGN.md 8.4 besides host-sim's own (1860 x 2480), and the scripts run at each.
SIM_SIZES := 2480x1860 1920x2560 1404x1872 1200x900
SIZE_SCRIPTS := menus looks race gallery ui finish well next entry arcade
# The finesse coach's script and the tap meter's at the devices' sizes as well (1200 x 900 pages the coach's intro, whose
# lines it reads, and the Handling page the other taps on).
COACH_SIZES := 2480x1860 1920x2560 1404x1872
COACH_SCRIPTS := escuela meter
# Slow devices (DESIGN.md 9, "Time in a pass"): the host's ms before the app draws, and the fuel the device runs a
# ms (a play pass is about 0.8M fuel: 20 ms and 32 ms here). The hand-played scripts run again on each, so play
# stays Fast when a pass takes time.
SLOW_DEVICES := 5:40000 8:25000
SLOW_SCRIPTS := device pause
# Grimoire 2.5.0's loop, and one that holds the clean while play's passes come (DESIGN.md 8.5): the same scripts again
# on each, with no time in a pass and on each slow device.
GRIMOIRES := keys-fast holds-clean
# Screen pace 50 (DESIGN.md 8.5): the pace script again on hosts whose floor for asked-for passes is 50 and 100
# (the loop over every script runs it on an older host, which answers -1), and on each slow device with a floor of
# 50; then pace 50 against pace 100 on those hosts, event for event (tools/host-sim/tests/pace.rs).
REDRAW_MINS := 50 100

.PHONY: check fmt fmt-check clippy test wasm sim pack scripts clean-sim toolchain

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
	@for size in $(SIM_SIZES); do for name in $(SIZE_SCRIPTS); do \
		s=tools/host-sim/scripts/$$name.txt; out=build/sim/$$name-$$size; mkdir -p $$out; \
		echo "sim: $$s at $$size"; \
		$(CARGO) run -q -p host-sim --release -- run $(WASM) $$s --size $$size --out $$out/ > $$out.log 2>&1 \
			|| { tail -20 $$out.log >&2; echo "sim: $$s at $$size failed ($$out.log)" >&2; exit 1; }; \
	done; done
	@for size in $(COACH_SIZES); do for name in $(COACH_SCRIPTS); do \
		s=tools/host-sim/scripts/$$name.txt; out=build/sim/$$name-$$size; mkdir -p $$out; \
		echo "sim: $$s at $$size"; \
		$(CARGO) run -q -p host-sim --release -- run $(WASM) $$s --size $$size --out $$out/ > $$out.log 2>&1 \
			|| { tail -20 $$out.log >&2; echo "sim: $$s at $$size failed ($$out.log)" >&2; exit 1; }; \
	done; done
	@for dev in $(SLOW_DEVICES); do for name in $(SLOW_SCRIPTS); do \
		host=$${dev%%:*}; fuel=$${dev##*:}; s=tools/host-sim/scripts/$$name.txt; out=build/sim/$$name-slow-$$host-$$fuel; \
		mkdir -p $$out; echo "sim: $$s on a slow device (host $$host ms, $$fuel fuel a ms)"; \
		$(CARGO) run -q -p host-sim --release -- run $(WASM) $$s --host-ms $$host --fuel-per-ms $$fuel --out $$out/ > $$out.log 2>&1 \
			|| { tail -20 $$out.log >&2; echo "sim: $$s on the slow device $$dev failed ($$out.log)" >&2; exit 1; }; \
	done; done
	@for grim in $(GRIMOIRES); do for dev in 0:0 $(SLOW_DEVICES); do for name in $(SLOW_SCRIPTS); do \
		host=$${dev%%:*}; fuel=$${dev##*:}; s=tools/host-sim/scripts/$$name.txt; out=build/sim/$$name-$$grim-$$host-$$fuel; \
		mkdir -p $$out; echo "sim: $$s on a Grimoire with $$grim (host $$host ms, $$fuel fuel a ms)"; \
		$(CARGO) run -q -p host-sim --release -- run $(WASM) $$s --$$grim --host-ms $$host --fuel-per-ms $$fuel --out $$out/ > $$out.log 2>&1 \
			|| { tail -20 $$out.log >&2; echo "sim: $$s with $$grim on $$dev failed ($$out.log)" >&2; exit 1; }; \
	done; done; done
	@for min in $(REDRAW_MINS); do \
		s=tools/host-sim/scripts/pace.txt; out=build/sim/pace-floor-$$min; mkdir -p $$out; \
		echo "sim: $$s on a host whose floor is $$min ms"; \
		$(CARGO) run -q -p host-sim --release -- run $(WASM) $$s --redraw-min $$min --out $$out/ > $$out.log 2>&1 \
			|| { tail -20 $$out.log >&2; echo "sim: $$s on a host whose floor is $$min failed ($$out.log)" >&2; exit 1; }; \
	done
	@for dev in $(SLOW_DEVICES); do \
		host=$${dev%%:*}; fuel=$${dev##*:}; s=tools/host-sim/scripts/pace.txt; out=build/sim/pace-floor-50-slow-$$host-$$fuel; \
		mkdir -p $$out; echo "sim: $$s on a slow device whose floor is 50 ms (host $$host ms, $$fuel fuel a ms)"; \
		$(CARGO) run -q -p host-sim --release -- run $(WASM) $$s --redraw-min 50 --host-ms $$host --fuel-per-ms $$fuel --out $$out/ > $$out.log 2>&1 \
			|| { tail -20 $$out.log >&2; echo "sim: $$s on the slow device $$dev with a floor of 50 failed ($$out.log)" >&2; exit 1; }; \
	done
	@echo "sim: pace 50 against pace 100 on each host, and a Grimoire that holds the clean (tools/host-sim/tests/pace.rs); the bare well and the end banner (tools/host-sim/tests/well.rs); the tap meter at its longest (tools/host-sim/tests/meter.rs)"
	@$(CARGO) test -q -p host-sim --release --test pace --test well --test meter -- --ignored
	@echo "sim: $(words $(SCRIPTS)) scripts passed, $(words $(SIZE_SCRIPTS)) at each of $(words $(SIM_SIZES)) more body sizes, the coach's and the tap meter's at $(words $(COACH_SIZES)), $(words $(SLOW_SCRIPTS)) on each of $(words $(SLOW_DEVICES)) slow devices and on $(words $(GRIMOIRES)) later Grimoires, and the pace script on $(words $(REDRAW_MINS)) more hosts and $(words $(SLOW_DEVICES)) slow ones"

pack: wasm
	$(CARGO) run -q -p pack --release -- --wasm $(WASM) --out dist
	@ls -l dist/muertris/

scripts:
	$(CARGO) test -p game-app --lib -- --ignored --exact bot::tests::write_play_scripts

clean-sim:
	rm -rf build/sim
