#!/bin/bash

set -e

echo "============================================"
echo "AegisVec Development Environment Setup"
echo "============================================"
echo ""

# Check if Rust is installed
if ! command -v rustc &> /dev/null; then
    echo "📦 Installing Rust..."
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
    source "$HOME/.cargo/env"
else
    echo "✓ Rust already installed: $(rustc --version)"
fi

# Update Rust
echo ""
echo "📦 Updating Rust toolchain..."
rustup update stable

# Install components
echo ""
echo "📦 Installing Rust components..."
rustup component add rustfmt clippy

# Install useful tools
echo ""
echo "📦 Installing development tools..."
cargo install cargo-watch || true
cargo install cargo-edit || true

# Check protoc
if ! command -v protoc &> /dev/null; then
    echo ""
    echo "⚠️  Protocol Buffers compiler (protoc) not found"
    echo "   Please install it:"
    echo "   - macOS: brew install protobuf"
    echo "   - Ubuntu: apt-get install protobuf-compiler"
    echo "   - Or download from: https://github.com/protocolbuffers/protobuf/releases"
else
    echo "✓ protoc already installed: $(protoc --version)"
fi

# Create data directories
echo ""
echo "📁 Creating data directories..."
mkdir -p data wal

# Check Python
if ! command -v python3 &> /dev/null; then
    echo ""
    echo "⚠️  Python 3 not found (needed for client)"
else
    echo "✓ Python already installed: $(python3 --version)"
fi

echo ""
echo "============================================"
echo "✓ Setup complete!"
echo "============================================"
echo ""
echo "Next steps:"
echo "  1. Build the project:    make build"
echo "  2. Run tests:            make test"
echo "  3. Start server:         make run"
echo "  4. Install Python client: make install-client"
echo ""
echo "For more information:"
echo "  - README.md"
echo "  - docs/quickstart.md"
echo "  - docs/architecture.md"
echo ""
