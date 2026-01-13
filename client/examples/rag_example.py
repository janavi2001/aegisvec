#!/usr/bin/env python3
"""
Example: RAG pipeline with AegisVec

This notebook demonstrates using AegisVec in a RAG (Retrieval Augmented Generation) workflow.
"""

import numpy as np
from aegisvec_client import AegisVecClient


def generate_embeddings(texts, dimension=384):
    """
    Generate mock embeddings for texts.
    In production, use sentence-transformers or similar.
    """
    np.random.seed(42)
    embeddings = []
    for text in texts:
        # Mock embedding based on text hash
        seed = hash(text) % 10000
        np.random.seed(seed)
        embedding = np.random.randn(dimension).astype(np.float32)
        # Normalize
        embedding = embedding / np.linalg.norm(embedding)
        embeddings.append(embedding.tolist())
    return embeddings


def main():
    print("AegisVec RAG Pipeline Demo")
    print("=" * 70)
    
    # Sample documents
    documents = [
        "Rust is a systems programming language focused on safety and performance.",
        "Vector databases enable semantic search over embeddings.",
        "HNSW is an efficient algorithm for approximate nearest neighbor search.",
        "Machine learning models can be deployed at scale using Kubernetes.",
        "Python is widely used for data science and machine learning workflows.",
    ]
    
    metadata = [
        {"topic": "programming", "language": "rust"},
        {"topic": "databases", "language": "general"},
        {"topic": "algorithms", "language": "general"},
        {"topic": "infrastructure", "language": "general"},
        {"topic": "programming", "language": "python"},
    ]
    
    print("\n1. Generating embeddings for documents...")
    embeddings = generate_embeddings(documents, dimension=128)
    print(f"   Generated {len(embeddings)} embeddings of dimension {len(embeddings[0])}")
    
    print("\n2. Connecting to AegisVec...")
    client = AegisVecClient("localhost:50051")
    
    print("\n3. Inserting documents into vector database...")
    ids = client.insert(embeddings, metadata)
    print(f"   Inserted {len(ids)} documents")
    
    print("\n" + "=" * 70)
    print("RAG Query Examples")
    print("=" * 70)
    
    # Query 1: Semantic search
    print("\n[Query 1] Semantic search: 'vector search algorithms'")
    query = "efficient algorithms for vector similarity search"
    query_embedding = generate_embeddings([query], dimension=128)[0]
    
    results = client.query(query_embedding, top_k=3)
    print("\nTop 3 results:")
    for i, result in enumerate(results, 1):
        doc_idx = list(client._vectors.keys()).index(result['id'])
        print(f"  {i}. Score: {result['score']:.4f}")
        print(f"     Text: {documents[doc_idx]}")
        print(f"     Metadata: {result['metadata']}")
    
    # Query 2: Filtered search
    print("\n" + "-" * 70)
    print("\n[Query 2] Filtered search: programming + topic filter")
    query = "programming languages for systems"
    query_embedding = generate_embeddings([query], dimension=128)[0]
    
    results = client.query(
        query_embedding,
        top_k=2,
        filter={"topic": "programming"}
    )
    print("\nTop 2 results (topic=programming):")
    for i, result in enumerate(results, 1):
        doc_idx = list(client._vectors.keys()).index(result['id'])
        print(f"  {i}. Score: {result['score']:.4f}")
        print(f"     Text: {documents[doc_idx]}")
        print(f"     Language: {result['metadata']['language']}")
    
    print("\n" + "=" * 70)
    print("\n✓ RAG pipeline demo complete!")
    print("\nNext steps:")
    print("  - Replace mock embeddings with sentence-transformers")
    print("  - Add more sophisticated filtering")
    print("  - Integrate with LLM for generation step")
    print("  - Scale to millions of documents")


if __name__ == "__main__":
    main()
