#!/bin/bash

# AegisVec Project Verification Script
# Checks that all components are in place

set -e

echo "============================================"
echo "AegisVec Project Verification"
echo "============================================"
echo ""

# Color codes
GREEN='\033[0;32m'
RED='\033[0;31m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

check_file() {
    if [ -f "$1" ]; then
        echo -e "${GREEN}✓${NC} $1"
        return 0
    else
        echo -e "${RED}✗${NC} $1 (MISSING)"
        return 1
    fi
}

check_dir() {
    if [ -d "$1" ]; then
        echo -e "${GREEN}✓${NC} $1/"
        return 0
    else
        echo -e "${RED}✗${NC} $1/ (MISSING)"
        return 1
    fi
}

ERRORS=0

echo "📋 Checking project structure..."
echo ""

echo "Root files:"
check_file "Cargo.toml" || ((ERRORS++))
check_file "README.md" || ((ERRORS++))
check_file "Makefile" || ((ERRORS++))
check_file "config.json" || ((ERRORS++))
check_file "setup.sh" || ((ERRORS++))
check_file "Dockerfile" || ((ERRORS++))
check_file "docker-compose.yml" || ((ERRORS++))

echo ""
echo "Documentation:"
check_file "PROJECT_SUMMARY.md" || ((ERRORS++))
check_file "GETTING_STARTED.md" || ((ERRORS++))
check_file "IMPLEMENTATION_DETAILS.md" || ((ERRORS++))
check_file "CONTRIBUTING.md" || ((ERRORS++))
check_file "CHANGELOG.md" || ((ERRORS++))
check_dir "docs" || ((ERRORS++))
check_file "docs/architecture.md" || ((ERRORS++))
check_file "docs/operations.md" || ((ERRORS++))
check_file "docs/quickstart.md" || ((ERRORS++))

echo ""
echo "Crates:"
check_dir "crates" || ((ERRORS++))
check_dir "crates/aegisvec-common" || ((ERRORS++))
check_file "crates/aegisvec-common/src/lib.rs" || ((ERRORS++))
check_dir "crates/aegisvec-storage" || ((ERRORS++))
check_file "crates/aegisvec-storage/src/lib.rs" || ((ERRORS++))
check_dir "crates/aegisvec-indexing" || ((ERRORS++))
check_file "crates/aegisvec-indexing/src/lib.rs" || ((ERRORS++))
check_dir "crates/aegisvec-query" || ((ERRORS++))
check_file "crates/aegisvec-query/src/lib.rs" || ((ERRORS++))
check_dir "crates/aegisvec-observability" || ((ERRORS++))
check_file "crates/aegisvec-observability/src/lib.rs" || ((ERRORS++))
check_dir "crates/aegisvec-server" || ((ERRORS++))
check_file "crates/aegisvec-server/src/main.rs" || ((ERRORS++))

echo ""
echo "Python Client:"
check_dir "client" || ((ERRORS++))
check_file "client/setup.py" || ((ERRORS++))
check_file "client/README.md" || ((ERRORS++))
check_file "client/aegisvec_client/__init__.py" || ((ERRORS++))
check_file "client/examples/rag_example.py" || ((ERRORS++))

echo ""
echo "Deployment:"
check_dir "k8s" || ((ERRORS++))
check_file "k8s/deployment.yaml" || ((ERRORS++))
check_dir ".github" || ((ERRORS++))
check_file ".github/workflows/ci.yml" || ((ERRORS++))
check_file "prometheus.yml" || ((ERRORS++))

echo ""
echo "============================================"

if [ $ERRORS -eq 0 ]; then
    echo -e "${GREEN}✓ All checks passed!${NC}"
    echo ""
    echo "Project statistics:"
    echo "  - Crates: 6"
    echo "  - Source files: $(find crates -name '*.rs' | wc -l | tr -d ' ')"
    echo "  - Documentation: $(find docs -name '*.md' | wc -l | tr -d ' ') files"
    echo "  - Python files: $(find client -name '*.py' | wc -l | tr -d ' ')"
    echo ""
    echo "Next steps:"
    echo "  1. Run ./setup.sh to install dependencies"
    echo "  2. Run make build to compile"
    echo "  3. Run make test to verify"
    echo "  4. Run make run to start server"
    echo "  5. Read GETTING_STARTED.md for details"
    echo ""
    exit 0
else
    echo -e "${RED}✗ $ERRORS file(s) missing!${NC}"
    echo ""
    echo "Some files are missing. Please check the errors above."
    exit 1
fi
