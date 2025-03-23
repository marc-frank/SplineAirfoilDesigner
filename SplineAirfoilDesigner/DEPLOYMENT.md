# Deployment Guide

This document describes how to deploy the SplineAirfoilDesigner application for different environments.

## Development Setup

For development, it's recommended to install the package in development mode:

```bash
# Clone the repository
git clone https://github.com/yourusername/SplineAirfoilDesigner.git
cd SplineAirfoilDesigner

# Create and activate a virtual environment (recommended)
python -m venv venv
source venv/bin/activate  # On Windows: venv\Scripts\activate

# Install in development mode
pip install -e .
```

## Standalone Application

For users who want to run the application without installing Python, you can create a standalone executable using PyInstaller:

```bash
# Install PyInstaller
pip install pyinstaller

# Create standalone executable
pyinstaller --name=SplineAirfoilDesigner --windowed --onefile main.py
```

The resulting executable will be in the `dist` directory.

## Application Package

To create a Python package that can be installed via pip:

```bash
# Build the package
python setup.py sdist bdist_wheel

# Install the package
pip install dist/SplineAirfoilDesigner-0.1.0-py3-none-any.whl
```

## Docker Container

For containerized deployment:

```bash
# Build Docker image
docker build -t splineairfoildesigner .

# Run container
docker run -p 8080:8080 splineairfoildesigner
```

## System Requirements

- OS: Windows, macOS, or Linux
- Memory: At least 4 GB RAM
- Disk Space: 100 MB minimum
- Display: 1280x800 minimum resolution

## Environment Variables

The application recognizes the following environment variables:

- `SPLINEAIRFOIL_DATA_DIR`: Directory for storing application data
- `SPLINEAIRFOIL_CONFIG_FILE`: Path to custom configuration file
- `SPLINEAIRFOIL_DEBUG`: Set to "1" to enable debug mode

## Troubleshooting

Common deployment issues:

1. **Missing PyQt5**: Ensure PyQt5 is installed with `pip install PyQt5`
2. **MatplotLib backend issues**: Set the backend with environment variable `MPLBACKEND=Qt5Agg`
3. **Permission errors**: Ensure the user has write access to the application directory
