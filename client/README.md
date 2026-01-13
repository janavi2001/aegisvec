# AegisVec Python Client

Simple Python client for AegisVec vector database.

## Installation

```bash
pip install -e .
```

## Usage

```python
from aegisvec_client import AegisVecClient

# Connect to server
client = AegisVecClient("localhost:50051")

# Insert vectors
vectors = [[0.1, 0.2, 0.3], [0.4, 0.5, 0.6]]
metadata = [{"country": "US", "age": 25}, {"country": "UK", "age": 30}]
ids = client.insert(vectors, metadata)

# Query
results = client.query(
    vector=[0.15, 0.25, 0.35],
    top_k=10,
    filter={"country": "US"}
)

for result in results:
    print(f"ID: {result['id']}, Score: {result['score']}")
```
