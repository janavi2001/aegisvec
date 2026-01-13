from setuptools import setup, find_packages

setup(
    name="aegisvec-client",
    version="0.1.0",
    description="Python client for AegisVec vector database",
    author="AegisVec Team",
    packages=find_packages(),
    install_requires=[
        "grpcio>=1.60.0",
        "grpcio-tools>=1.60.0",
        "numpy>=1.24.0",
    ],
    python_requires=">=3.8",
)
