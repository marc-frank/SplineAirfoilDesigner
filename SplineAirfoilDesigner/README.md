# Spline Airfoil Designer

## Project Description

Spline Airfoil Designer is an open-source, cross-platform tool that converts standard airfoil coordinate data into control point splines suitable for import into CAD software. This tool bridges the gap between aerodynamic analysis and mechanical design by enabling precise control of airfoil geometry through spline representations.

## Key Features

- **Coordinate Import**: Parse standard airfoil formats (Selig, UIUC, Lednicer) from files or online databases
- **Spline Conversion**: Transform discrete coordinates into B-spline or NURBS control points with adjustable parameters
- **Interactive Visualization**: Real-time display of original airfoil points, fitted spline, and control points
- **Control Point Editing**: Manual adjustment of control points with immediate visual feedback
- **Parameterization Options**: Various fitting methods with user-configurable parameters (degree, knot placement, etc.)
- **CAD Export**: Generate output files compatible with major CAD systems (STEP, IGES, DXF)
- **Profile Analysis**: Basic tools for analyzing curvature, thickness distribution, and other geometric properties
- **Batch Processing**: Convert multiple airfoils in a single operation

## Technical Approach

The application is developed in Python using:

- NumPy/SciPy for numerical operations and spline mathematics
- PyQt5 for the cross-platform GUI
- Matplotlib for visualization
- NURBS-Python (geomdl) for B-spline and NURBS evaluation
- Custom algorithms for airfoil geometry analysis

## Target Users

- Aerospace engineers and designers
- UAV/drone developers
- Wind turbine designers
- Academic researchers
- RC aircraft hobbyists
- Hydrofoil designers

## Benefits

This tool will significantly streamline the workflow between aerodynamic analysis and CAD modeling, reducing errors from manual recreation of airfoil shapes and enabling more precise control of airfoil geometry in the design process.

## Installation

### Prerequisites

- Python 3.7+
- pip (Python package installer)

### Steps

1 Clone the repository or download the source code:

```bash
git clone https://github.com/yourusername/SplineAirfoilDesigner.git
cd SplineAirfoilDesigner
```

2 Install the required dependencies:

```bash
pip install -r requirements.txt
```

3 Launch the application:

```bash
python main.py
```

## Usage Guide

### Importing Airfoil Data

1. Launch Spline Airfoil Designer
2. Navigate to the "Reference Points" tab in the right panel
3. Click "Browse..." to locate and select an airfoil .dat file
4. Click "Load Points" to import the coordinates
5. Use "Align to X-Axis" and "Normalize Coordinates" as needed

### Creating Control Points

1. After importing reference points, click "Create Control Points from Reference"
2. Switch to the "Control Points" tab to view and edit the generated control points
3. Adjust individual control points by editing the table values

### Working with Multiple Airfoils

1. Use the "New Airfoil" button in the toolbar to create additional airfoils
2. Select from built-in templates like NACA 4-digit airfoils
3. Manage visibility using checkboxes in the left panel's airfoil list

### Exporting Results

1. Select the airfoil to export
2. Use File > Export or the export button
3. Choose the desired format (DAT, CSV, DXF)
4. Configure export options and save

## Project Structure

[Add project structure details here]

## Development

[Information for contributors]

## License

[Your chosen license]
