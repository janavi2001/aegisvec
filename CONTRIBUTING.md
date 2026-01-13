# Contributing to AegisVec

Thank you for your interest in contributing to AegisVec! This document provides guidelines for contributing to the project.

## Code of Conduct

- Be respectful and inclusive
- Focus on constructive feedback
- Help create a welcoming environment

## Getting Started

### Prerequisites

- Rust 1.75+ (stable)
- Protocol Buffers compiler (`protoc`)
- Git

### Setup

```bash
# Clone repository
git clone https://github.com/yourusername/aegisvec.git
cd aegisvec

# Setup development environment
make setup

# Run tests
make test
```

## Development Workflow

### 1. Create a Branch

```bash
git checkout -b feature/my-feature
# or
git checkout -b fix/my-bugfix
```

### 2. Make Changes

- Write clean, idiomatic Rust code
- Add tests for new functionality
- Update documentation as needed

### 3. Run Checks

```bash
# Format code
make fmt

# Run linter
make clippy

# Run tests
make test

# All checks
make check
```

### 4. Commit

Use conventional commit messages:

```
feat: add GPU-accelerated distance computation
fix: resolve WAL corruption on crash
docs: update architecture documentation
test: add property-based tests for segment decoder
perf: optimize HNSW graph construction
```

### 5. Push and Create PR

```bash
git push origin feature/my-feature
```

Then create a Pull Request on GitHub.

## Code Style

### Rust

- Follow [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/)
- Use `cargo fmt` for formatting
- Pass `cargo clippy` without warnings
- Maximum line length: 100 characters

### Documentation

- Use `///` for public API documentation
- Include examples in doc comments
- Keep README.md up to date

## Testing

### Unit Tests

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_feature() {
        // Test implementation
    }
}
```

### Integration Tests

Place in `tests/` directory:

```rust
// tests/integration_test.rs
use aegisvec_storage::StorageEngine;

#[tokio::test]
async fn test_end_to_end() {
    // Test implementation
}
```

### Benchmarks

```rust
use criterion::{black_box, criterion_group, criterion_main, Criterion};

fn bench_search(c: &mut Criterion) {
    c.bench_function("brute_force_search", |b| {
        b.iter(|| {
            // Benchmark code
        });
    });
}

criterion_group!(benches, bench_search);
criterion_main!(benches);
```

## Areas for Contribution

### High Priority

- [ ] SIMD optimizations for distance computation
- [ ] Product Quantization (PQ) implementation
- [ ] Distributed Raft implementation
- [ ] gRPC API implementation
- [ ] More comprehensive property-based tests

### Medium Priority

- [ ] Query result caching
- [ ] Async compaction scheduler
- [ ] Improved metadata filter engine
- [ ] Multi-vector queries
- [ ] Streaming replication

### Documentation

- [ ] API reference documentation
- [ ] Tutorial for beginners
- [ ] Performance tuning guide
- [ ] Deployment best practices

### Testing

- [ ] Chaos testing framework
- [ ] Jepsen-style consistency tests
- [ ] Large-scale benchmarks
- [ ] Fuzz testing for all parsers

## Pull Request Guidelines

### Before Submitting

- [ ] All tests pass (`make test`)
- [ ] Code is formatted (`make fmt`)
- [ ] No clippy warnings (`make clippy`)
- [ ] Documentation updated
- [ ] CHANGELOG.md updated (if applicable)

### PR Description

Include:
- What changed and why
- Related issues (if any)
- Breaking changes (if any)
- Performance impact (if applicable)

Example:

```markdown
## Summary
Implements SIMD-accelerated distance computation for x86_64 platforms.

## Changes
- Added AVX2 intrinsics for Euclidean distance
- Fallback to scalar implementation on other platforms
- Benchmarks show 3-4x speedup

## Performance
- Brute force search: 50ms → 15ms (3.3x faster)
- Measured on Intel i7-9700K with 100K vectors

Closes #42
```

## Review Process

1. Automated checks run on CI
2. Maintainer reviews code
3. Address feedback
4. Merge when approved

## Questions?

- Open an issue for bugs or feature requests
- Start a discussion for design questions
- Check existing issues and PRs first

## License

By contributing, you agree that your contributions will be licensed under the Apache-2.0 License.
