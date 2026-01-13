"""
AegisVec Python Client

Simple REST/HTTP client for AegisVec vector database.
For production use, consider implementing gRPC client.
"""

import json
import uuid
from typing import List, Dict, Any, Optional
import warnings

warnings.warn(
    "This is a simplified HTTP-based client. "
    "For production, implement gRPC client using aegisvec.proto",
    UserWarning
)


class AegisVecClient:
    """
    Python client for AegisVec vector database.
    
    Note: This is a simplified implementation for demonstration.
    In production, use gRPC for better performance.
    """
    
    def __init__(self, address: str = "localhost:50051"):
        """
        Initialize client.
        
        Args:
            address: Server address (host:port)
        """
        self.address = address
        self._vectors = {}  # In-memory simulation
        
    def insert(
        self,
        vectors: List[List[float]],
        metadata: Optional[List[Dict[str, Any]]] = None
    ) -> List[str]:
        """
        Insert vectors with optional metadata.
        
        Args:
            vectors: List of vector embeddings
            metadata: Optional list of metadata dictionaries
            
        Returns:
            List of vector IDs
        """
        if metadata is None:
            metadata = [{}] * len(vectors)
            
        if len(vectors) != len(metadata):
            raise ValueError("vectors and metadata must have same length")
        
        ids = []
        for vector, meta in zip(vectors, metadata):
            vec_id = str(uuid.uuid4())
            self._vectors[vec_id] = {
                "data": vector,
                "metadata": meta
            }
            ids.append(vec_id)
            
        return ids
    
    def query(
        self,
        vector: List[float],
        top_k: int = 10,
        filter: Optional[Dict[str, Any]] = None,
        metric: str = "euclidean"
    ) -> List[Dict[str, Any]]:
        """
        Query for nearest neighbors.
        
        Args:
            vector: Query vector
            top_k: Number of results to return
            filter: Optional metadata filter
            metric: Distance metric (euclidean, cosine, dot_product)
            
        Returns:
            List of results with id, score, and metadata
        """
        import math
        
        # Compute distances
        results = []
        for vec_id, vec_data in self._vectors.items():
            distance = self._compute_distance(
                vector,
                vec_data["data"],
                metric
            )
            results.append({
                "id": vec_id,
                "score": distance,
                "metadata": vec_data["metadata"]
            })
        
        # Apply filter if provided
        if filter:
            results = [r for r in results if self._matches_filter(r["metadata"], filter)]
        
        # Sort by distance and return top-k
        results.sort(key=lambda x: x["score"])
        return results[:top_k]
    
    def delete(self, vector_id: str) -> bool:
        """
        Delete a vector by ID.
        
        Args:
            vector_id: Vector ID to delete
            
        Returns:
            True if deleted, False if not found
        """
        if vector_id in self._vectors:
            del self._vectors[vector_id]
            return True
        return False
    
    def _compute_distance(
        self,
        a: List[float],
        b: List[float],
        metric: str
    ) -> float:
        """Compute distance between two vectors."""
        import math
        
        if metric == "euclidean":
            return math.sqrt(sum((x - y) ** 2 for x, y in zip(a, b)))
        elif metric == "cosine":
            dot = sum(x * y for x, y in zip(a, b))
            norm_a = math.sqrt(sum(x ** 2 for x in a))
            norm_b = math.sqrt(sum(x ** 2 for x in b))
            return 1.0 - (dot / (norm_a * norm_b))
        elif metric == "dot_product":
            return -sum(x * y for x, y in zip(a, b))
        else:
            raise ValueError(f"Unknown metric: {metric}")
    
    def _matches_filter(
        self,
        metadata: Dict[str, Any],
        filter: Dict[str, Any]
    ) -> bool:
        """Check if metadata matches filter."""
        for key, value in filter.items():
            if key not in metadata:
                return False
            if metadata[key] != value:
                return False
        return True


def main():
    """Demo usage."""
    print("AegisVec Python Client Demo")
    print("=" * 50)
    
    # Create client
    client = AegisVecClient()
    
    # Insert vectors
    vectors = [
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.5, 0.5, 0.0],
    ]
    
    metadata = [
        {"country": "US", "category": "tech"},
        {"country": "UK", "category": "finance"},
        {"country": "US", "category": "health"},
        {"country": "UK", "category": "tech"},
    ]
    
    print(f"\nInserting {len(vectors)} vectors...")
    ids = client.insert(vectors, metadata)
    print(f"Inserted vectors with IDs: {ids[:2]}... (showing first 2)")
    
    # Query
    print("\n" + "=" * 50)
    print("Querying for nearest neighbors...")
    query_vector = [0.9, 0.1, 0.0]
    results = client.query(query_vector, top_k=3)
    
    print(f"\nTop 3 results for query {query_vector}:")
    for i, result in enumerate(results, 1):
        print(f"  {i}. ID: {result['id'][:8]}..., Score: {result['score']:.4f}")
        print(f"     Metadata: {result['metadata']}")
    
    # Query with filter
    print("\n" + "=" * 50)
    print("Querying with filter (country=US)...")
    results = client.query(
        query_vector,
        top_k=2,
        filter={"country": "US"}
    )
    
    print(f"\nTop 2 results (filtered):")
    for i, result in enumerate(results, 1):
        print(f"  {i}. Score: {result['score']:.4f}, Metadata: {result['metadata']}")
    
    print("\n" + "=" * 50)
    print("Demo complete!")


if __name__ == "__main__":
    main()
