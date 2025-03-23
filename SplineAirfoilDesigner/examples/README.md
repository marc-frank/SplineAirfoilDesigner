# Example Airfoil Files

This directory contains example airfoil files that can be used with the SplineAirfoilDesigner application.

## Available Examples

- `naca0012.dat`: NACA 0012 symmetric airfoil - a common baseline airfoil for testing

## Using Example Files

To use these example files in the application:

1. Launch SplineAirfoilDesigner
2. Go to the "Reference Points" tab on the right panel
3. Click "Browse..." and navigate to this directory
4. Select the desired .dat file
5. Click "Load Points" to import the coordinates
6. Use "Align to X-Axis" and "Normalize Coordinates" as needed

## File Format

The airfoil .dat files follow the Selig format:

- First line contains the airfoil name
- Subsequent lines contain x and y coordinates, starting from the trailing edge
- Points proceed along the upper surface to the leading edge, then along the lower surface back to the trailing edge

Example:
