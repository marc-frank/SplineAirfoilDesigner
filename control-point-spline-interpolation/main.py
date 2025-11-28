"""
Airfoil Profile Viewer - main entry point
Launches the application and handles high-level initialization.
"""
import sys
import os
import ctypes
import traceback
import numpy as np
from PyQt5 import QtWidgets, QtGui

from airfoil_data import Airfoil
from airfoil_viewer import AirfoilWindow

def check_dependencies():
    """Check for required dependencies and report availability"""
    try:
        import geomdl
        print(f"NURBS library found (geomdl {geomdl.__version__})")
        has_geomdl = True
    except ImportError:
        print("NURBS library (geomdl) not found - some features will use fallbacks")
        print("To install: pip install geomdl")
        has_geomdl = False
    
    try:
        import scipy
        print(f"SciPy found ({scipy.__version__})")
        has_scipy = True
    except ImportError:
        print("SciPy not found - required for calculations")
        has_scipy = False
    
    return has_geomdl and has_scipy

def main():
    # Check dependencies
    check_dependencies()
    
    # Set the application ID for Windows taskbar icon
    if sys.platform == 'win32':
        myappid = 'yourdomain.airfoilprofileviewer.1.0'  # Your app ID - can be any string
        ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID(myappid)

    # Create Qt application
    app = QtWidgets.QApplication([])
    
    # Set application icon for the taskbar
    icon_path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "assets", "icon/BezierAirfoilDesigner_icon.png")
    if os.path.exists(icon_path):
        app.setWindowIcon(QtGui.QIcon(icon_path))
    
    try:
        # Load the airfoil data
        # airfoil_file = "assets/airfoils/AG34.dat"
        airfoil_file = "assets/airfoils/PW 2019 3m.dat"
        
        print(f"Loading airfoil data from: {airfoil_file}")
        airfoil = Airfoil(filename=airfoil_file)
        
        print("Airfoil loaded, checking control points...")
        control_points = airfoil.get_control_points()
        print(f"Control points shape: {control_points.shape}")
        
        print("Checking spline points...")
        spline_points = airfoil.get_spline_points()
        if spline_points is not None:
            print(f"Spline points shape: {spline_points.shape}")
        else:
            print("No spline points generated")
        
        print("Creating window...")
        window = AirfoilWindow(airfoil)
        window.show()
        
        # Make the window object accessible for debugging/inspection
        sys.window = window
        
        print("Application started successfully")
        exit_code = app.exec_()
        sys.exit(exit_code)
    except Exception as e:
        print(f"Error starting application: {e}")
        print(f"Detailed traceback:")
        traceback.print_exc()
        
        # Show error dialog
        error_dialog = QtWidgets.QMessageBox()
        error_dialog.setIcon(QtWidgets.QMessageBox.Critical)
        error_dialog.setText(f"Application Error")
        error_dialog.setInformativeText(str(e))
        error_dialog.setDetailedText(traceback.format_exc())
        error_dialog.setWindowTitle("Error")
        error_dialog.exec_()
        sys.exit(1)

if __name__ == "__main__":
    main()
