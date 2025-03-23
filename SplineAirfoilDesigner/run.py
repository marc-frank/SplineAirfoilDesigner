#!/usr/bin/env python3
"""
Run script for SplineAirfoilDesigner.

This script provides a simple way to launch the application without
installing it as a package.
"""

import sys
import os
import traceback

# Add the current directory to the path
current_dir = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, current_dir)

# Try to import the main function and handle any errors
try:
    from main import main
    
    if __name__ == "__main__":
        main()
except ImportError as e:
    print(f"Error importing main module: {e}")
    print("\nTraceback:")
    traceback.print_exc()
    
    # Check if ui/main_window.py exists
    main_window_path = os.path.join(current_dir, "ui", "main_window.py")
    direct_main_window_path = os.path.join(current_dir, "main_window.py")
    
    if not os.path.exists(main_window_path) and not os.path.exists(direct_main_window_path):
        print("\nError: main_window.py file not found.")
        print(f"Expected at: {main_window_path} or {direct_main_window_path}")
    
    # List available Python files to help with debugging
    print("\nAvailable Python files in project directory:")
    for root, dirs, files in os.walk(current_dir):
        for file in files:
            if file.endswith(".py"):
                rel_path = os.path.relpath(os.path.join(root, file), current_dir)
                print(f"  {rel_path}")
    
    sys.exit(1)
