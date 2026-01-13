FROM rust:1.75 as builder

WORKDIR /usr/src/aegisvec

# Copy workspace files
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates

# Build release binary
RUN cargo build --release --bin aegisvec-server

# Runtime image
FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

# Copy binary from builder
COPY --from=builder /usr/src/aegisvec/target/release/aegisvec-server /app/

# Copy config
COPY config.json /app/

# Create data directories
RUN mkdir -p /app/data /app/wal

EXPOSE 50051 9090

CMD ["./aegisvec-server", "--addr", "0.0.0.0:50051"]
