# Run by `poly build` inside the output's support/ directory. poly writes every module of a profile
# (features, libraries and the poly-* kit modules) as ../PROFILE/<module>.swift and rewrites only
# files that changed, so these file targets rebuild just what is out of date.
#
# POLY_BUILD_MODE=debug (the default of `poly build`) compiles incrementally: one object per module
# through the swift-output-file-map.json poly writes, so an edit recompiles only what it affects.
# `poly build … --release` passes release: one whole-module optimised compile.
MODE ?= $(or $(POLY_BUILD_MODE),debug)
ifeq ($(MODE),release)
FLAGS := -O -wmo -num-threads 8
else
# No -g here: with debug info, swift-driver's incremental mode fails a no-change rebuild
# (cannotResolveTempPath) and, with -emit-module-path, can skip linking on a cold one.
FLAGS := -Onone -incremental -enable-batch-mode -j 8 -output-file-map swift-output-file-map.json \
	-emit-dependencies
endif
.PHONY: mac ios FORCE

# Holds the last mode, rewritten only when it changes: switching modes rebuilds.
%/.build/mode: FORCE
	@mkdir -p $(@D); echo $(MODE) | cmp -s - $@ || echo $(MODE) > $@

mac: ../mac/Notes ../mac/notes-host
# The shared Rust host (also used by the Windows and Linux builds); cargo is incremental.
../mac/notes-host: FORCE
	cargo build --release --manifest-path host/Cargo.toml
	cmp -s host/target/release/notes-host $@ || cp host/target/release/notes-host $@
../mac/Notes: $(wildcard ../mac/*.swift) ../mac/.build/mode
	cd ../mac && xcrun swiftc -module-cache-path $(abspath ../mac)/.module-cache -parse-as-library \
		-module-name Notes $(FLAGS) $(notdir $(wildcard ../mac/*.swift)) -o Notes

APP := ../ios/Notes.app
ios: $(APP)/Notes
$(APP)/Notes: $(wildcard ../ios/*.swift) ../ios/.build/mode ios/Info.plist
	mkdir -p $(APP)
	cd ../ios && xcrun --sdk iphonesimulator swiftc -target arm64-apple-ios17.0-simulator \
		-module-cache-path $(abspath ../ios)/.module-cache -parse-as-library -module-name Notes \
		$(FLAGS) $(notdir $(wildcard ../ios/*.swift)) -o Notes.app/Notes
	cp ios/Info.plist $(APP)/Info.plist
	codesign -s - --force $(APP)
