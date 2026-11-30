# Run inside the ejected support/ directory.
.PHONY: host mac
host:
	cargo build --locked --manifest-path host/Cargo.toml
mac: host
	cp host/target/debug/catalog-host ../mac/catalog-host
	xcrun swiftc -parse-as-library -module-cache-path ../mac/.module-cache ../mac/bookmarks/macos.swift -o ../mac/CatalogApp
