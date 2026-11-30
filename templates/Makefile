.PHONY: build
build:
	cargo build --locked --release --manifest-path ../core/Cargo.toml --target-dir ../core/target
	xcrun swiftc -module-cache-path .module-cache -parse-as-library -O -I include App.swift ../core/target/release/libpoly_core.a -o PolyApp
