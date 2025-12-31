"""
Spline Airfoil Designer - Main Application Entry Point

This module serves as the entry point for the SplineAirfoilDesigner application.
It initializes the application and shows the main window.
"""
import sys
import os
import traceback
from PyQt5.QtWidgets import QApplication, QMessageBox
from PyQt5.QtCore import QSettings

# Try to import packages and show helpful error if missing
try:
    import numpy
    import matplotlib
    import scipy
    import geomdl
except ImportError as e:
    missing_package = str(e).split("'")[1]
    app = QApplication([])
    QMessageBox.critical(
        None, 
        "Missing Dependency",
        f"Required package '{missing_package}' is not installed.\n\n"
        f"Please install it using:\npip install {missing_package}"
    )
    sys.exit(1)

# Import the main window class
try:
    # Try importing from the ui package first
    from ui.main_window import MainWindow
except ImportError:
    try:
        # Try importing directly (for compatibility during development)
        from ui.main_window import MainWindow
    except ImportError:
        app = QApplication([])
        QMessageBox.critical(
            None,
            "Error: Could not import MainWindow class",
            "Make sure either ui/main_window.py or main_window.py exists.\n\n"
            f"Current directory: {os.getcwd()}\n"
            "Check the traceback for more details."
        )
        traceback.print_exc()
        sys.exit(1)

def main():
    """
    Application entry point - initializes the QApplication and shows the main window
    """
    app = QApplication(sys.argv)
    
    # Set application info
    app.setApplicationName("Spline Airfoil Designer")
    app.setApplicationVersion("0.1.0")
    app.setOrganizationName("SplineAirfoilDesigner")
    
    # Load settings
    settings = QSettings("SplineAirfoilDesigner", "SplineAirfoilDesigner")
    
    # Check if dark mode is enabled in settings
    use_dark_mode = settings.value("ui/use_dark_mode", False, type=bool)
    
    # Apply theme if dark mode is enabled
    if use_dark_mode:
        try:
            from ui.theme import set_dark_theme
            set_dark_theme(app)
        except Exception as e:
            print(f"Error setting dark theme: {e}")
    
    # Create and show the main window
    window = MainWindow()
    
    # Set dark mode action state based on settings
    if hasattr(window, 'dark_mode_action'):
        window.dark_mode_action.setChecked(use_dark_mode)
    
    window.show()
    
    # Start the event loop
    sys.exit(app.exec_())

if __name__ == "__main__":
    main()
