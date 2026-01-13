.PHONY: all build test clean run docker fmt clippy bench docs install

# Default target
all: build

# Build all crates in release mode
build:
	@echo "Building AegisVec..."
	cargo build --release --workspace

# Build in debug mode
build-debug:
	@echo "Building AegisVec (debug)..."
	cargo build --workspace

# Run all tests
test:
	@echo "Running tests..."
	cargo test --workspace --verbose

# Run tests with output
test-verbose:
	@echo "Running tests (verbose)..."
	cargo test --workspace -- --nocapture

# Clean build artifacts
clean:
	@echo "Cleaning..."
	cargo clean
	rm -rf data/ wal/ telemetry.db

# Run the server
run:
	@echo "Starting AegisVec server..."
	cargo run --bin aegisvec-server

# Run with release optimizations
run-release:
	@echo "Starting AegisVec server (release)..."
	cargo run --release --bin aegisvec-server

# Format code
fmt:
	@echo "Formatting code..."
	cargo fmt --all

# Check formatting
fmt-check:
	@echo "Checking formatting..."
	cargo fmt --all -- --check

# Run clippy linter
clippy:
	@echo "Running clippy..."
	cargo clippy --all-targets --all-features -- -D warnings

# Run benchmarks
bench:
	@echo "Running benchmarks..."
	cargo bench --workspace

# Generate documentation
docs:
	@echo "Generating documentation..."
	cargo doc --no-deps --workspace --open

# Build Docker image
docker:
	@echo "Building Docker image..."
	docker build -t aegisvec:latest .

# Run with docker-compose
docker-up:
	@echo "Starting services with docker-compose..."
	docker-compose up -d

# Stop docker-compose services
docker-down:
	@echo "Stopping services..."
	docker-compose down

# View docker logs
docker-logs:
	docker-compose logs -f aegisvec

# Install Python client
install-client:
	@echo "Installing Python client..."
	cd client && pip install -e .

# Run Python demo
demo-python:
	@echo "Running Python demo..."
	cd client && python -m aegisvec_client

# Run RAG example
demo-rag:
	@echo "Running RAG example..."
	python client/examples/rag_example.py

# Check all (formatting, clippy, tests)
check: fmt-check clippy test
	@echo "All checks passed!"

# Setup development environment
setup:
	@echo "Setting up development environment..."
	rustup component add rustfmt clippy
	cargo install cargo-watch
	@echo "Setup complete!"

# Watch and rebuild on changes
watch:
	cargo watch -x check -x test -x run

# Production build with optimizations
build-prod:
	@echo "Building for production..."
	RUSTFLAGS="-C target-cpu=native" cargo build --release --workspace
	strip target/release/aegisvec-server

# Create release tarball
package:
	@echo "Creating release package..."
	mkdir -p release
	cp target/release/aegisvec-server release/
	cp config.json release/
	cp README.md release/
	tar czf aegisvec-$(shell date +%Y%m%d).tar.gz release/
	rm -rf release/
	@echo "Package created: aegisvec-$(shell date +%Y%m%d).tar.gz"

# Help
help:
	@echo "AegisVec Makefile Commands:"
	@echo ""
	@echo "  make build          - Build all crates (release)"
	@echo "  make test           - Run all tests"
	@echo "  make run            - Run the server"
	@echo "  make docker         - Build Docker image"
	@echo "  make docker-up      - Start with docker-compose"
	@echo "  make fmt            - Format code"
	@echo "  make clippy         - Run linter"
	@echo "  make check          - Run all checks"
	@echo "  make docs           - Generate documentation"
	@echo "  make demo-python    - Run Python demo"
	@echo "  make demo-rag       - Run RAG example"
	@echo "  make clean          - Clean build artifacts"
	@echo "  make help           - Show this help"
	@echo ""
