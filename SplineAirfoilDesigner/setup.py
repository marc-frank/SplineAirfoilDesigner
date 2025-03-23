"""
Setup script for SplineAirfoilDesigner package
"""

from setuptools import setup, find_packages

with open("README.md", "r", encoding="utf-8") as fh:
    long_description = fh.read()

with open("requirements.txt", "r", encoding="utf-8") as fh:
    requirements = [line.strip() for line in fh if line.strip() and not line.startswith("#")]

setup(
    name="SplineAirfoilDesigner",
    version="0.1.0",
    author="MSFra",
    description="A tool for designing airfoils using B-spline control points",
    long_description=long_description,
    long_description_content_type="text/markdown",
    url="https://github.com/MSFra/SplineAirfoilDesigner",
    packages=find_packages(),
    classifiers=[
        "Programming Language :: Python :: 3",
        "License :: OSI Approved :: MIT License",
        "Operating System :: OS Independent",
        "Development Status :: 3 - Alpha",
        "Topic :: Scientific/Engineering :: Visualization",
    ],
    python_requires=">=3.7",
    install_requires=requirements,
    entry_points={
        "console_scripts": [
            "splineairfoil=ui.main_window:main",
        ],
    },
)
