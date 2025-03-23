# Contributing to Spline Airfoil Designer

Thank you for your interest in contributing to Spline Airfoil Designer! This document provides guidelines and information for contributors.

## Development Environment Setup

1. Clone the repository:

   ```bash
   git clone https://github.com/yourusername/SplineAirfoilDesigner.git
   cd SplineAirfoilDesigner
   ```

2. Create a virtual environment (recommended):

   ```bash
   python -m venv venv
   source venv/bin/activate  # On Windows: venv\Scripts\activate
   ```

3. Install development dependencies:

   ```bash
   pip install -r requirements.txt
   ```

4. Install the package in development mode:

   ```bash
   pip install -e .
   ```

## Project Structure

The project follows a modular architecture:

- `ui/`: Contains user interface components
- `models/`: Contains data models and business logic
- `utils/`: Contains utility functions and helpers
- `examples/`: Contains example airfoil data files
- `tests/`: Contains unit tests (planned)

## Coding Standards

We follow PEP 8 style guidelines for Python code. Please ensure your code adheres to these standards.

- Use 4 spaces for indentation (not tabs)
- Use docstrings for modules, classes, and functions
- Keep line length under 100 characters
- Use clear, descriptive variable and function names

## Pull Request Process

1. Fork the repository and create your branch from `main`
2. Make your changes and ensure they meet our coding standards
3. Update documentation as necessary
4. Test your changes thoroughly
5. Open a Pull Request with a clear description of the changes

## Feature Requests and Bug Reports

Please use GitHub Issues to submit feature requests and bug reports. Include as much detail as possible:

- For bugs: Include steps to reproduce, expected behavior, and actual behavior
- For features: Include clear use cases and expected functionality

## License

By contributing to this project, you agree that your contributions will be licensed under the project's license (currently pending).
