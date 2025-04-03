"""
Main Window Module

This module contains the MainWindow class which is the primary container for the
application user interface.
"""

import sys
import os
import numpy as np
from PyQt5.QtWidgets import (QMainWindow, QWidget, QHBoxLayout, QSplitter, 
                            QToolBar, QAction, QStatusBar, QMessageBox, 
                            QDialog, QFileDialog, QApplication, QUndoStack,
                            QUndoCommand)  # Added QUndoCommand here
from PyQt5.QtCore import Qt, QSize, QSettings
from PyQt5.QtGui import QIcon  # Removed QUndoCommand from here

# Import UI components from the modular structure
try:
    from ui.airfoil_list import AirfoilListWidget
    from ui.plot_widget import PlotWidget
    from ui.control_points import ControlPointsTableWidget
    from ui.reference_points import ReferencePointsWidget
    # We'll need to implement these other modules
    from ui.control_tabs import ControlTabWidget
    from ui.dialogs import NewAirfoilDialog
except ImportError:
    # Fallback imports during transition
    # These might still be defined in the original monolithic file
    from airfoil_list import AirfoilListWidget
    from plot_widget import PlotWidget
    from control_points import ControlPointsTableWidget
    from reference_points import ReferencePointsWidget
    # Define placeholder imports for these
    from control_tabs import ControlTabWidget
    from dialogs import NewAirfoilDialog

# Add import for view options dialog
try:
    from ui.view_options import ViewOptionsDialog
except ImportError:
    # Fallback import
    try:
        from view_options import ViewOptionsDialog
    except ImportError:
        print("Warning: Could not import ViewOptionsDialog")

# Model imports 
try:
    from models.airfoil import AirfoilModel
except ImportError:
    # Placeholder for AirfoilModel if not yet implemented
    class AirfoilModel:
        # Removed create_naca_airfoil method from fallback
        
        @classmethod
        def create_empty_airfoil(cls, name, num_points=16):
            x = np.linspace(0, 1, num_points)
            y = np.zeros_like(x)
            return {'visible': True, 'control_x': x, 'control_y': y}

# Add commands for undo/redo
class ControlPointCommand(QUndoCommand):
    """Undoable command for control point changes"""
    
    def __init__(self, window, airfoil_name, point_index, old_x, old_y, new_x, new_y):
        super().__init__(f"Move control point {point_index} in {airfoil_name}")
        self.window = window
        self.airfoil_name = airfoil_name
        self.point_index = point_index
        self.old_x = old_x
        self.old_y = old_y
        self.new_x = new_x
        self.new_y = new_y
    
    def undo(self):
        """Restore the old X and Y values"""
        if self.airfoil_name in self.window.airfoils:
            airfoil = self.window.airfoils[self.airfoil_name]
            can_undo_x = ('control_x' in airfoil and len(airfoil['control_x']) > self.point_index)
            can_undo_y = ('control_y' in airfoil and len(airfoil['control_y']) > self.point_index)
            if can_undo_x and can_undo_y:
                # 1. Update data only
                airfoil['control_x'][self.point_index] = self.old_x
                airfoil['control_y'][self.point_index] = self.old_y
                
                # 2. Trigger full plot update 
                self.window.plot_widget.update_plot(self.window.airfoils, self.window.airfoil_visibility)
                
                # 3. Update table if needed
                if self.airfoil_name == self.window.current_airfoil:
                   self.window.update_control_points_display()
    
    def redo(self):
        """Apply the new X and Y values"""
        if self.airfoil_name in self.window.airfoils:
            airfoil = self.window.airfoils[self.airfoil_name]
            can_redo_x = ('control_x' in airfoil and len(airfoil['control_x']) > self.point_index)
            can_redo_y = ('control_y' in airfoil and len(airfoil['control_y']) > self.point_index)
            if can_redo_x and can_redo_y:
                # 1. Update data only
                airfoil['control_x'][self.point_index] = self.new_x
                airfoil['control_y'][self.point_index] = self.new_y
                
                # 2. Trigger full plot update
                self.window.plot_widget.update_plot(self.window.airfoils, self.window.airfoil_visibility)
                
                # 3. Update table if needed
                if self.airfoil_name == self.window.current_airfoil:
                   self.window.update_control_points_display()

class MainWindow(QMainWindow):
    """
    Main application window that contains all UI components and orchestrates their interaction.
    """
    
    def __init__(self):
        super().__init__()
        self.setWindowTitle("Spline Airfoil Designer")
        self.setMinimumSize(1200, 800)
        
        # Dictionary to store airfoil data
        self.airfoils = {}    
        self.current_airfoil = None
        self.airfoil_visibility = {}
        # Initialize undo stack
        self.undo_stack = QUndoStack(self)
        
        # Add theme check from system settings
        self.dark_mode_default = self.should_use_dark_mode()
        
        # Initialize UI components
        self._init_ui()
        self._create_toolbar()
        self._create_menubar()  # Add menu bar
        self._connect_signals()
        
        # Create the handler for background tasks
        try:
            from main_window_handler import MainWindowHandler
            self.handler = MainWindowHandler(self)
            self.handler.status_message.connect(self.status_bar.showMessage)
            self.handler.airfoil_updated.connect(self.on_airfoil_updated)
        except Exception as e:
            print(f"Error creating MainWindowHandler: {e}")
        
        # Create default airfoil
        self._create_default_airfoil()
        
        # Apply initial theme
        self.apply_theme(self.dark_mode_default)
        
    def should_use_dark_mode(self):
        """Check if system is using dark mode"""
        try:
            # Try to detect system theme
            import platform
            if platform.system() == 'Windows':
                try:
                    import winreg
                    registry = winreg.ConnectRegistry(None, winreg.HKEY_CURRENT_USER)
                    key = winreg.OpenKey(registry, r'Software\Microsoft\Windows\CurrentVersion\Themes\Personalize')
                    value, _ = winreg.QueryValueEx(key, 'AppsUseLightTheme')
                    return value == 0  # 0 means dark mode
                except:
                    pass
                    
            # For macOS (not fully tested)
            elif platform.system() == 'Darwin':
                try:
                    import subprocess
                    cmd = 'defaults read -g AppleInterfaceStyle'
                    result = subprocess.run(cmd, shell=True, text=True, capture_output=True)
                    return result.stdout.strip() == 'Dark'
                except:
                    pass
        except:
            pass
            
        # Default to light mode if we can't detect
        return False
        
    def apply_theme(self, use_dark_mode):
        """Apply the selected theme to the application"""
        try:
            from ui.theme import toggle_theme
            toggle_theme(QApplication.instance(), use_dark_mode)
            
            # Update the menu item
            if hasattr(self, 'dark_mode_action'):
                self.dark_mode_action.setChecked(use_dark_mode)
            
            # Update plot widget with new theme
            if hasattr(self, 'plot_widget'):
                self.plot_widget.toggle_theme(use_dark_mode)
                
            # Save theme preference to settings
            settings = QSettings("SplineAirfoilDesigner", "SplineAirfoilDesigner")
            settings.setValue("ui/use_dark_mode", use_dark_mode)
                
            # Update status bar
            theme_name = "Dark" if use_dark_mode else "Light"
            self.status_bar.showMessage(f"Applied {theme_name} theme")
        except Exception as e:
            print(f"Error applying theme: {e}")
            self.status_bar.showMessage("Failed to apply theme")
            
    def _init_ui(self):
        """Initialize the UI components and layout"""
        # Create the central widget and layout
        central_widget = QWidget()
        self.setCentralWidget(central_widget)
        main_layout = QHBoxLayout(central_widget)
        
        # Create splitter for resizable panels
        self.splitter = QSplitter(Qt.Horizontal)
        main_layout.addWidget(self.splitter)
        
        # Create components 
        self.airfoil_list = AirfoilListWidget()
        self.plot_widget = PlotWidget()
        self.control_tabs = ControlTabWidget()
        
        # Add components to splitter
        self.splitter.addWidget(self.airfoil_list)
        self.splitter.addWidget(self.plot_widget)
        self.splitter.addWidget(self.control_tabs)
        
        # Store reference to spline settings widget for convenience
        self.spline_settings_widget = self.control_tabs.get_spline_settings_widget()
        
        # Set splitter stretch factors
        self.splitter.setStretchFactor(0, 1)  # Airfoil list
        self.splitter.setStretchFactor(1, 4)  # Plot area
        self.splitter.setStretchFactor(2, 2)  # Control panel
        
        # Create status bar
        self.status_bar = QStatusBar()
        self.setStatusBar(self.status_bar)
        self.status_bar.showMessage("Ready")
    
    def _create_toolbar(self):
        """Create the main toolbar with actions"""
        toolbar = QToolBar("Main Toolbar")
        toolbar.setIconSize(QSize(16, 16))
        self.addToolBar(toolbar)
        
        # Add actions
        new_action = QAction("New Airfoil", self)
        new_action.setStatusTip("Create a new airfoil")
        new_action.triggered.connect(self.on_new_airfoil)
        toolbar.addAction(new_action)
        
        # Undo action
        undo_action = self.undo_stack.createUndoAction(self, "Undo")
        undo_action.setShortcut("Ctrl+Z")
        undo_action.setStatusTip("Undo last action")
        toolbar.addAction(undo_action)
        
        # Redo action
        redo_action = self.undo_stack.createRedoAction(self, "Redo")
        redo_action.setShortcut("Ctrl+Y")
        redo_action.setStatusTip("Redo last action")
        toolbar.addAction(redo_action)
        
        # Save action
        save_action = QAction("Save", self)
        save_action.setStatusTip("Save current airfoil")
        save_action.triggered.connect(self.on_save_airfoil)
        toolbar.addAction(save_action)
        
        # Close action
        close_action = QAction("Close", self)
        close_action.setStatusTip("Close current airfoil")
        close_action.triggered.connect(self.on_close_airfoil)
        toolbar.addAction(close_action)
    
    def _create_menubar(self):
        """Create the main menu bar with actions"""
        menubar = self.menuBar()
        
        # File menu
        file_menu = menubar.addMenu("&File")
        # New airfoil action
        new_action = QAction("&New Airfoil...", self)
        new_action.setShortcut("Ctrl+N")
        new_action.triggered.connect(self.on_new_airfoil)
        file_menu.addAction(new_action)
        
        # Add save action
        save_action = QAction("&Save", self)
        save_action.setShortcut("Ctrl+S")
        save_action.triggered.connect(self.on_save_airfoil)
        file_menu.addAction(save_action)
        
        # Add save all action
        save_all_action = QAction("Save &All", self)
        save_all_action.setShortcut("Ctrl+Shift+S")
        save_all_action.triggered.connect(self.on_save_all_airfoils)
        file_menu.addAction(save_all_action)
        
        # Import action
        import_menu = file_menu.addMenu("&Import")
        
        import_dat_action = QAction("&DAT File...", self)
        import_dat_action.triggered.connect(self.on_import_dat)
        import_menu.addAction(import_dat_action)
        
        # Export action
        export_action = QAction("&Export...", self)
        export_action.setShortcut("Ctrl+E")
        export_action.triggered.connect(self.on_export_airfoil)
        file_menu.addAction(export_action)
        
        file_menu.addSeparator()
        
        # Exit action
        exit_action = QAction("E&xit", self)
        exit_action.setShortcut("Alt+F4")
        exit_action.triggered.connect(self.close)
        file_menu.addAction(exit_action)
        
        # Edit menu
        edit_menu = menubar.addMenu("&Edit")
        
        # Undo/Redo actions using undo stack
        undo_action = self.undo_stack.createUndoAction(self, "&Undo")
        undo_action.setShortcut("Ctrl+Z")
        edit_menu.addAction(undo_action)
        
        redo_action = self.undo_stack.createRedoAction(self, "&Redo")
        redo_action.setShortcut("Ctrl+Y")
        edit_menu.addAction(redo_action)
        
        edit_menu.addSeparator()
        
        # View menu
        view_menu = menubar.addMenu("&View")
        
        # Add visualization options
        view_options_action = QAction("&Visualization Options...", self)
        view_options_action.triggered.connect(self.on_view_options)
        view_menu.addAction(view_options_action)
        
        view_menu.addSeparator()
        
        # Toggle reference points
        show_reference_action = QAction("Show &Reference Points", self)
        show_reference_action.setCheckable(True)
        show_reference_action.setChecked(True)
        view_menu.addAction(show_reference_action)
        
        # Toggle control points
        show_control_action = QAction("Show &Control Points", self)
        show_control_action.setCheckable(True)
        show_control_action.setChecked(True)
        view_menu.addAction(show_control_action)
        
        # Toggle control polygon
        show_polygon_action = QAction("Show Control &Polygon", self)
        show_polygon_action.setCheckable(True)
        show_polygon_action.setChecked(True)
        view_menu.addAction(show_polygon_action)
        
        # Add theme toggle
        view_menu.addSeparator()
        self.dark_mode_action = QAction("&Dark Mode", self)
        self.dark_mode_action.setCheckable(True)
        self.dark_mode_action.setChecked(False)
        self.dark_mode_action.triggered.connect(self.toggle_dark_mode)
        view_menu.addAction(self.dark_mode_action)
        
        # Help menu
        help_menu = menubar.addMenu("&Help")
        
        # About action
        about_action = QAction("&About", self)
        about_action.triggered.connect(self.on_about)
        help_menu.addAction(about_action)
    
    def _connect_signals(self):
        """Connect signals between UI components"""
        # Connect airfoil list signals
        self.airfoil_list.airfoil_selected.connect(self.on_airfoil_selected)
        self.airfoil_list.airfoil_visibility_changed.connect(self.on_airfoil_visibility_changed)
        self.airfoil_list.airfoil_delete_requested.connect(self.on_close_airfoil)
        self.airfoil_list.new_airfoil_requested.connect(self.on_new_airfoil)
        
        # Connect control points table signals
        try:
            # Connect table edits to the appropriate handler
            self.control_tabs.control_points_table.control_points_changed.connect(self._handle_table_control_points_change)
        except Exception as e:
            print(f"Could not connect control points table signals: {e}")
        
        # Connect reference points signals
        try:
            # Connect signal for when reference points are loaded/modified
            self.control_tabs.ref_points_widget.reference_points_changed.connect(self.on_reference_points_changed)
            # Connect signal for requesting control point creation
            self.control_tabs.ref_points_widget.create_control_points_requested.connect(self.on_create_control_points_requested)
        except Exception as e:
            print(f"Could not connect reference points signals: {e}")

        # Connect plot widget signals for dragging control points
        self.plot_widget.control_point_changed.connect(self.on_control_point_changed)

        # Connect spline settings signals
        if self.spline_settings_widget:
            self.spline_settings_widget.num_control_points_changed.connect(self._handle_num_control_points_change)
            self.spline_settings_widget.degree_changed.connect(self._handle_degree_change)

        # Other signals will be connected as the components are implemented
    
    def _create_default_airfoil(self):
        """Create the default airfoil shown when the application starts"""
        airfoil_name = "Default Empty" # Changed default name
        default_num_points = 16
        default_degree = 3
        try:
            # Use AirfoilModel to create an empty airfoil as default
            # For now, let's directly create the dictionary with necessary defaults
            x = np.linspace(0, 1, default_num_points)
            y = np.zeros_like(x)
            default_airfoil_data = {
                'visible': True, 
                'control_x': x, 
                'control_y': y,
                'num_control_points': default_num_points, # Store number of points
                'degree': default_degree, # Store degree
                'ref_x': np.array([]), # Initialize ref points
                'ref_y': np.array([])
            }
            self.airfoils[airfoil_name] = default_airfoil_data

            # Add to list and set as current
            self.airfoil_list.add_airfoil(airfoil_name)
            self.current_airfoil = airfoil_name
            self.airfoil_visibility[airfoil_name] = True
            
            # Update the plot
            self.plot_widget.update_plot(self.airfoils, self.airfoil_visibility)
            # Update control points display (which includes spline settings)
            self.update_control_points_display()

        except Exception as e:
            QMessageBox.critical(self, "Error", f"Failed to create default airfoil '{airfoil_name}': {e}")
            print(f"Error creating default airfoil: {e}")

    def on_new_airfoil(self):
        """Handle creating a new airfoil"""
        dialog = NewAirfoilDialog(self)
        if dialog.exec_() == QDialog.Accepted:
            airfoil_data = dialog.get_airfoil_data()
            self.create_new_airfoil(airfoil_data)
    
    def on_close_airfoil(self):
        """Close (remove) the current airfoil"""
        if not self.current_airfoil:
            return
        
        # Ask for confirmation
        reply = QMessageBox.question(
            self, 'Close Airfoil',
            f"Are you sure you want to close '{self.current_airfoil}'?",
            QMessageBox.Yes | QMessageBox.No, QMessageBox.No
        )
        
        if reply == QMessageBox.No:
            return
        
        # Get the list of all airfoils to find the next one to select
        airfoil_names = self.airfoil_list.get_airfoil_names()
        
        # Remove the airfoil from the list widget
        if self.airfoil_list.remove_airfoil(self.current_airfoil):
            # Remove from the data dictionaries
            if self.current_airfoil in self.airfoils:
                del self.airfoils[self.current_airfoil]
            
            if self.current_airfoil in self.airfoil_visibility:
                del self.airfoil_visibility[self.current_airfoil]
            
            # Find the next airfoil to select
            next_airfoil = None
            remaining_airfoils = [name for name in airfoil_names if name != self.current_airfoil]
            
            if remaining_airfoils:
                # Select the next available airfoil
                next_airfoil = remaining_airfoils[0]
                self.current_airfoil = next_airfoil
            else:
                # No airfoils left, create a new default one
                self.current_airfoil = None
                self._create_default_airfoil()
            
            # Update the plot
            self.plot_widget.update_plot(self.airfoils, self.airfoil_visibility)
            
            # Show status message
            self.status_bar.showMessage(f"Closed airfoil: {self.current_airfoil}")
    
    def on_airfoil_selected(self, airfoil_name):
        """Handle selection of an airfoil in the list"""
        self.current_airfoil = airfoil_name
        self.update_control_points_display() # This now updates spline settings too
    
    def on_airfoil_visibility_changed(self, airfoil_name, visible):
        """Handle visibility changes for an airfoil"""
        self.airfoil_visibility[airfoil_name] = visible
        
        # Update the plot to show/hide the airfoil
        self.plot_widget.update_plot(self.airfoils, self.airfoil_visibility)
        
        # Also update the spline settings tab
        num_points = len(airfoil_data.get('control_x', [])) 
        degree = airfoil_data.get('degree', 3) # Get degree or default
        # Use the stored number of points if available, otherwise calculate
        target_num_points = airfoil_data.get('num_control_points', num_points)
        if target_num_points < degree + 1:
            target_num_points = degree + 1 # Ensure minimum points
        if self.spline_settings_widget:
            self.spline_settings_widget.set_values(target_num_points, degree)
    
    def update_control_points_display(self):
        """Update the control points display with the current airfoil data"""
        if self.current_airfoil in self.airfoils:
            try:
                self.control_tabs.update_control_points_display(self.airfoils[self.current_airfoil])
            except Exception as e:
                print(f"Error updating control points: {e}")
                # Safe fallback - at least we won't crash
                pass
    
    def create_new_airfoil(self, airfoil_data):
        """Create a new airfoil based on the template type and parameters"""
        name = airfoil_data["name"]
        
        # Check if name already exists
        if name in self.airfoils:
            # Add a suffix to make the name unique
            base_name = name
            counter = 1
            while name in self.airfoils:
                name = f"{base_name} ({counter})"
                counter += 1
        
        # Create the new airfoil using the AirfoilModel (only empty template now)
        try:
            num_points = airfoil_data["control_points"]
            degree = 3 # Default degree for new airfoils
            x = np.linspace(0, 1, num_points)
            y = np.zeros_like(x)
            self.airfoils[name] = {
                'visible': True, 
                'control_x': x, 
                'control_y': y,
                'num_control_points': num_points, # Store intended number
                'degree': degree, # Store degree
                'ref_x': np.array([]),
                'ref_y': np.array([])
            }
                
        except Exception as e:
            # Fallback to direct creation (only empty)
            print(f"Using fallback airfoil creation: {e}")
            num_points = airfoil_data.get("control_points", 16)
            degree = 3
            x = np.linspace(0, 1, num_points)
            y = np.zeros_like(x)
            self.airfoils[name] = {
                'visible': True, 
                'control_x': x, 
                'control_y': y,
                'num_control_points': num_points,
                'degree': degree,
                'ref_x': np.array([]),
                'ref_y': np.array([])
            }
        
        # Add to the list in the UI
        self.airfoil_list.add_airfoil(name)
        
        # Set as current airfoil
        self.current_airfoil = name
        
        # Update visibility dictionary
        self.airfoil_visibility[name] = True
        
        # Update the plot
        self.plot_widget.update_plot(self.airfoils, self.airfoil_visibility)
        
        # Update the status bar
        self.status_bar.showMessage(f"Created new airfoil: {name}")

    def on_import_dat(self):
        """Import an airfoil from a DAT file"""
        file_name, _ = QFileDialog.getOpenFileName(
            self, "Import Airfoil DAT File", "", 
            "DAT Files (*.dat);;All Files (*)"
        )
        
        if not file_name:
            return
        
        try:
            # Import utility functions - handles import from new modular structure or fallback
            try:
                from utils.io import read_dat_file
                from utils.geometry import normalize_airfoil
            except ImportError:
                # Implement minimal fallback versions if needed
                def read_dat_file(file_path):
                    x_coords = []
                    y_coords = []
                    with open(file_path, 'r') as f:
                        lines = f.readlines()
                    
                    for line in lines[1:]:  # Skip header
                        try:
                            parts = line.strip().split()
                            if len(parts) >= 2:
                                x_coords.append(float(parts[0]))
                                y_coords.append(float(parts[1]))
                        except:
                            continue
                    
                    return np.array(x_coords), np.array(y_coords)
                
                def normalize_airfoil(x, y):
                    x_min, x_max = np.min(x), np.max(x)
                    x_norm = (x - x_min) / (x_max - x_min)
                    y_norm = y / (x_max - x_min)
                    return x_norm, y_norm
            
            # Get the base filename for the airfoil name
            import os
            base_name = os.path.splitext(os.path.basename(file_name))[0]
            
            # Make sure the name is unique
            name = base_name
            i = 1
            while name in self.airfoils:
                name = f"{base_name} ({i})"
                i += 1
            
            # Read the data points
            x, y = read_dat_file(file_name)
            
            # Normalize coordinates
            x_norm, y_norm = normalize_airfoil(x, y)
            
            # Define default spline settings for imported airfoils
            default_num_points = 16
            default_degree = 3

            # Fit initial control points
            try:
                from models.airfoil_utils import fit_control_points
                control_x, control_y = fit_control_points(x_norm, y_norm, default_num_points, degree=default_degree)
            except Exception as fit_e:
                print(f"Warning: Failed to fit initial control points during import: {fit_e}")
                # Fallback: use basic approximation
                control_x = np.linspace(0, 1, default_num_points)
                control_y = np.zeros(default_num_points)
                
            # Create data dict directly with all necessary fields
            airfoil_data = {
                'visible': True,
                'ref_x': x_norm,
                'ref_y': y_norm,
                'control_x': control_x,
                'control_y': control_y,
                'num_control_points': default_num_points, # Store the number used
                'degree': default_degree # Store the degree used
            }
            
            # Add to our airfoils dictionary
            self.airfoils[name] = airfoil_data
            
            # Add to the UI list
            self.airfoil_list.add_airfoil(name)
            
            # Update visibility dictionary
            self.airfoil_visibility[name] = True
            
            # Set as current airfoil
            self.current_airfoil = name
            
            # Update the plot
            self.plot_widget.update_plot(self.airfoils, self.airfoil_visibility)
            
            # Update the status bar
            self.status_bar.showMessage(f"Imported airfoil: {name}")
            
        except Exception as e:
            QMessageBox.critical(self, "Import Error", f"Failed to import airfoil: {str(e)}")

    def on_export_airfoil(self):
        """Export the current airfoil to a file"""
        if not self.current_airfoil or self.current_airfoil not in self.airfoils:
            QMessageBox.warning(self, "Export Error", "No airfoil selected to export")
            return
        
        try:
            # Import the export dialog
            from ui.dialogs import ExportDialog
        except ImportError:
            QMessageBox.critical(self, "Export Error", "Export functionality not available (missing dialog)")
            return
        
        # Show the export dialog
        dialog = ExportDialog(self)
        if dialog.exec_() != QDialog.Accepted:
            return
        
        # Get export settings
        settings = dialog.get_export_settings()
        
        # Let the user choose the save location
        file_format = settings['format']
        filter_map = {
            'dat': "DAT Files (*.dat)",
            'csv': "CSV Files (*.csv)",
            'dxf': "DXF Files (*.dxf)"
        }
        
        file_name, _ = QFileDialog.getSaveFileName(
            self, "Save Airfoil", 
            f"{self.current_airfoil}.{file_format}", 
            filter_map.get(file_format, "All Files (*)")
        )
        
        if not file_name:
            return
        
        # Make sure the file has the correct extension
        if not file_name.lower().endswith(f'.{file_format}'):
            file_name += f'.{file_format}'
        
        try:
            # Get the airfoil data
            airfoil_data = self.airfoils[self.current_airfoil]
            
            # Import utility functions
            try:
                from utils.io import write_dat_file, export_to_csv, export_to_dxf
            except ImportError:
                QMessageBox.critical(self, "Export Error", "Export functionality not available (missing utilities)")
                return
            
            # Handle different export formats
            if file_format == 'dat':
                # For DAT files, we need x,y coordinates
                if settings['point_type'] == 'reference' and 'ref_x' in airfoil_data and 'ref_y' in airfoil_data:
                    # Use reference points
                    x = airfoil_data['ref_x']
                    y = airfoil_data['ref_y']
                else:
                    # Use curve points (evaluate spline)
                    from utils.spline import evaluate_bspline
                    if 'control_x' in airfoil_data and 'control_y' in airfoil_data:
                        curve_x, curve_y = evaluate_bspline(
                            airfoil_data['control_x'], 
                            airfoil_data['control_y'],
                            settings['num_points']
                        )
                        x = np.array(curve_x)
                        y = np.array(curve_y)
                    else:
                        # Fallback if no proper data available
                        QMessageBox.critical(self, "Export Error", "No suitable data found for DAT export")
                        return
                
                # Now export to DAT file
                write_dat_file(file_name, x, y, self.current_airfoil, settings['precision'])
                
            elif file_format == 'csv':
                # Export all data to CSV
                export_to_csv(file_name, airfoil_data)
                
            elif file_format == 'dxf':
                # Export to DXF format
                export_to_dxf(file_name, airfoil_data)
            
            # Show success message
            self.status_bar.showMessage(f"Exported {self.current_airfoil} to {file_name}")
            
        except Exception as e:
            QMessageBox.critical(self, "Export Error", f"Failed to export airfoil: {str(e)}")

    def on_about(self):
        """Show the About dialog"""
        QMessageBox.about(
            self, 
            "About Spline Airfoil Designer",
            """<h1>Spline Airfoil Designer</h1>
            <p>Version 0.1.0</p>
            <p>A tool that converts standard airfoil coordinate data into control point splines
            suitable for import into CAD software.</p>
            <p>Developed with Python, PyQt, and the NURBS-Python (geomdl) library.</p>
            """
        )

    def on_airfoil_updated(self, name, data):
        """Handle updates to an airfoil's data from external sources"""
        if name in self.airfoils:
            self.airfoils[name] = data
            
            # Update the display if this is the current airfoil
            if self.current_airfoil == name:
                self.update_control_points_display()
            
            # Update the plot
            self.plot_widget.update_plot(self.airfoils, self.airfoil_visibility)

    def toggle_dark_mode(self, checked):
        """Toggle between light and dark themes"""
        self.apply_theme(checked)

    def on_control_point_changed(self, airfoil_name, point_index, orig_x, orig_y, final_x, final_y):
        """Handle a single control point change originating FROM THE PLOT (dragging)."""
        if airfoil_name in self.airfoils:
            # Data in self.airfoils already updated during drag.
            
            # Create and push an undoable command using the received values
            command = ControlPointCommand(self, airfoil_name, point_index, 
                                          orig_x, orig_y, 
                                          final_x, final_y)
            self.undo_stack.push(command)
            
            # Update the control points display in the table to match the plot
            # This should only be called if the changed airfoil is the current one
            if airfoil_name == self.current_airfoil:
                self.update_control_points_display()
            
            # Status message (optional)
            # self.status_bar.showMessage(f"Moved point {point_index} in {airfoil_name}")

    def on_save_airfoil(self):
        """Save the current airfoil to a file"""
        if not self.current_airfoil:
            self.status_bar.showMessage("No airfoil selected to save")
            return
            
        file_name, _ = QFileDialog.getSaveFileName(
            self, "Save Airfoil", f"{self.current_airfoil}.json", 
            "JSON Files (*.json);;All Files (*)"
        )
        
        if not file_name:
            return
            
        try:
            # Import json module
            import json
            
            # Get airfoil data
            airfoil_data = self.airfoils.get(self.current_airfoil, {})
            
            # Convert numpy arrays to lists for JSON serialization
            serializable_data = {}
            for key, value in airfoil_data.items():
                if isinstance(value, np.ndarray):
                    serializable_data[key] = value.tolist()
                else:
                    serializable_data[key] = value
            
            # Save to file
            with open(file_name, 'w') as f:
                json.dump(serializable_data, f, indent=2)
            
            self.status_bar.showMessage(f"Saved {self.current_airfoil} to {file_name}")
            
        except Exception as e:
            QMessageBox.critical(self, "Save Error", f"Failed to save airfoil: {str(e)}")
    
    def on_save_all_airfoils(self):
        """Save all airfoils to a directory"""
        if not self.airfoils:
            self.status_bar.showMessage("No airfoils to save")
            return
            
        directory = QFileDialog.getExistingDirectory(
            self, "Select Directory to Save Airfoils"
        )
        
        if not directory:
            return
            
        try:
            # Import json module
            import json
            import os
            
            # Save each airfoil
            for name, data in self.airfoils.items():
                # Create a safe filename
                safe_name = "".join(c if c.isalnum() else "_" for c in name)
                file_path = os.path.join(directory, f"{safe_name}.json")
                
                # Convert numpy arrays to lists for JSON serialization
                serializable_data = {}
                for key, value in data.items():
                    if isinstance(value, np.ndarray):
                        serializable_data[key] = value.tolist()
                    else:
                        serializable_data[key] = value
                
                # Save to file
                with open(file_path, 'w') as f:
                    json.dump(serializable_data, f, indent=2)
            
            self.status_bar.showMessage(f"Saved {len(self.airfoils)} airfoils to {directory}")
            
        except Exception as e:
            QMessageBox.critical(self, "Save Error", f"Failed to save airfoils: {str(e)}")
    
    def on_view_options(self):
        """Show the view options dialog"""
        try:
            # Get current options from plot widget
            current_options = {
                'show_distances': getattr(self.plot_widget, 'show_distance_lines', False),
                'show_curvature': getattr(self.plot_widget, 'show_curvature', False),
                'show_thickness': getattr(self.plot_widget, 'show_thickness', False),
                'show_camber': getattr(self.plot_widget, 'show_camber', False),
                'show_nose_radius': getattr(self.plot_widget, 'show_nose_radius', False)
            }
            
            # Show options dialog
            dialog = ViewOptionsDialog(self, current_options)
            if dialog.exec_() == QDialog.Accepted:
                # Apply new options
                new_options = dialog.get_options()
                self.plot_widget.set_display_options(new_options)
                
                # Update status bar
                active_options = [k.replace('show_', '') for k, v in new_options.items() if v]
                if active_options:
                    self.status_bar.showMessage(f"Showing: {', '.join(active_options)}")
                else:
                    self.status_bar.showMessage("All visualization options disabled")
                    
        except Exception as e:
            self.status_bar.showMessage(f"Error showing view options: {str(e)}")

    def on_control_points_changed(self, control_points):
        """Handle changes to control points from the table"""
        if not self.current_airfoil:
            return
        
        # Check if this airfoil exists
        if self.current_airfoil in self.airfoils:
            # Get the current data
            airfoil_data = self.airfoils[self.current_airfoil].copy()
            
            # Update with the new control points
            for key, value in control_points.items():
                airfoil_data[key] = np.array(value)
            
            # Update the stored data
            self.airfoils[self.current_airfoil] = airfoil_data
            
            # Update the plot
            self.plot_widget.update_plot(self.airfoils, self.airfoil_visibility)
            
            # Show status message
            self.status_bar.showMessage(f"Updated control points for {self.current_airfoil}")
    
    def on_reference_points_changed(self, ref_points):
        """Handle changes to reference points"""
        if not self.current_airfoil:
            return
        
        # Check if this airfoil exists
        if self.current_airfoil in self.airfoils:
            # Get the current data
            airfoil_data = self.airfoils[self.current_airfoil].copy()
            
            # Update with the new reference points
            if 'x' in ref_points and 'y' in ref_points:
                airfoil_data['ref_x'] = ref_points['x']
                airfoil_data['ref_y'] = ref_points['y']
            
            # Update the stored data
            self.airfoils[self.current_airfoil] = airfoil_data
            
            # Update the plot
            self.plot_widget.update_plot(self.airfoils, self.airfoil_visibility)
            
            # Show status message
            self.status_bar.showMessage(f"Updated reference points for {self.current_airfoil}")

    def on_create_control_points_requested(self):
        """Handle request to create control points from reference points"""
        if not self.current_airfoil or self.current_airfoil not in self.airfoils:
            self.status_bar.showMessage("No airfoil selected to create control points for")
            return

        airfoil_data = self.airfoils[self.current_airfoil]

        if 'ref_x' not in airfoil_data or 'ref_y' not in airfoil_data or \
           len(airfoil_data['ref_x']) < 2 or len(airfoil_data['ref_y']) < 2: # Need at least 2 points
            self.status_bar.showMessage("Not enough reference points available for the current airfoil")
            return

        try:
            # Import the fitting function
            from models.airfoil_utils import fit_control_points

            # Get reference points
            ref_x = airfoil_data['ref_x']
            ref_y = airfoil_data['ref_y']

            # Get the desired number of points and degree from the spline settings widget
            if self.spline_settings_widget:
                num_control_points, spline_degree = self.spline_settings_widget.get_values()
            else:
                # Fallback if widget isn't available
                num_control_points = airfoil_data.get('num_control_points', 16)
                spline_degree = airfoil_data.get('degree', 3)
                print("Warning: Spline settings widget not found, using stored/default values.")

            # Ensure num_control_points is valid for the degree
            if num_control_points <= spline_degree:
                num_control_points = spline_degree + 1
                if self.spline_settings_widget:
                    # Update widget value if it was invalid
                    self.spline_settings_widget.set_values(num_control_points, spline_degree)

            # Fit control points using values from the settings tab
            control_x, control_y = fit_control_points(ref_x, ref_y, num_control_points, degree=spline_degree)

            # Update the airfoil data
            airfoil_data['control_x'] = control_x
            airfoil_data['control_y'] = control_y
            airfoil_data['num_control_points'] = num_control_points # Store the number used
            airfoil_data['degree'] = spline_degree # Store the degree used

            # Update the plot
            self.plot_widget.update_plot(self.airfoils, self.airfoil_visibility)

            # Update the control points table display
            self.update_control_points_display()

            self.status_bar.showMessage(f"Created {len(control_x)} control points from reference for {self.current_airfoil}")

        except ImportError:
            QMessageBox.critical(self, "Error", "Could not import 'fit_control_points' function.")
            self.status_bar.showMessage("Error: Control point fitting function not found.")
        except Exception as e:
            QMessageBox.critical(self, "Error", f"Failed to create control points: {str(e)}")
            self.status_bar.showMessage(f"Error creating control points: {e}")

    # Renamed from on_control_points_changed to avoid conflict
    def _handle_table_control_points_change(self, control_points_dict):
        """Handle changes to control points originating FROM THE TABLE."""
        # TODO: Implement Undo/Redo for table changes
        if not self.current_airfoil:
            return
        
        if self.current_airfoil in self.airfoils:
            airfoil_data = self.airfoils[self.current_airfoil].copy()
            
            # Update with the new control points dictionary
            for key, value in control_points_dict.items():
                airfoil_data[key] = np.array(value) # Ensure numpy array
            
            self.airfoils[self.current_airfoil] = airfoil_data
            self.plot_widget.update_plot(self.airfoils, self.airfoil_visibility)
            self.status_bar.showMessage(f"Updated control points for {self.current_airfoil} from table")

    def _handle_num_control_points_change(self, num_points):
        """Handle change in the number of control points spinbox."""
        if not self.current_airfoil or not self.spline_settings_widget:
            return
        
        airfoil_data = self.airfoils[self.current_airfoil]
        current_degree = airfoil_data.get('degree', 3)

        # Ensure new number of points is valid for the degree
        if num_points <= current_degree:
             # This case should be handled by the widget's logic, but double-check
             print(f"Warning: Attempted to set num_control_points ({num_points}) less than or equal to degree ({current_degree}). Adjusting.")
             num_points = current_degree + 1
             # Update the widget silently if it's out of sync
             self.spline_settings_widget.set_values(num_points, current_degree)

        # Store the new target number of points
        airfoil_data['num_control_points'] = num_points

        # If reference points exist, re-fit the control points
        if 'ref_x' in airfoil_data and 'ref_y' in airfoil_data and len(airfoil_data['ref_x']) >= 2:
            try:
                from models.airfoil_utils import fit_control_points
                ref_x = airfoil_data['ref_x']
                ref_y = airfoil_data['ref_y']
                
                # Fit with new number of points and current degree
                control_x, control_y = fit_control_points(ref_x, ref_y, num_points, degree=current_degree)
                
                # Update control points in data
                airfoil_data['control_x'] = control_x
                airfoil_data['control_y'] = control_y
                
                self.status_bar.showMessage(f"Re-fitted {self.current_airfoil} with {num_points} control points")

            except Exception as e:
                QMessageBox.critical(self, "Error", f"Failed to re-fit control points: {str(e)}")
                self.status_bar.showMessage(f"Error re-fitting control points: {e}")
                # Optionally revert the num_control_points change if fitting fails? Depends on desired behavior.
        else:
            # If no ref points, we just store the number for next time 'fit' is called.
            # We might want to add/remove points from the existing control_x/y, but that's complex.
            # For now, just update the plot which will use the existing points but the *stored* degree.
            self.status_bar.showMessage(f"Set target control points to {num_points} for {self.current_airfoil}. Re-fit from reference if needed.")

        # Update plot and table regardless of fitting
        self.plot_widget.update_plot(self.airfoils, self.airfoil_visibility)
        self.update_control_points_display() # Updates table and ensures settings widget reflects state

    def _handle_degree_change(self, degree):
        """Handle change in the spline degree spinbox."""
        if not self.current_airfoil or not self.spline_settings_widget:
            return

        airfoil_data = self.airfoils[self.current_airfoil]
        current_num_points = airfoil_data.get('num_control_points', len(airfoil_data.get('control_x', [])))

        # Ensure current number of points is valid for the new degree
        min_points_needed = degree + 1
        if current_num_points < min_points_needed:
            # If the current number isn't enough, increase it and update the widget
            airfoil_data['num_control_points'] = min_points_needed
            # Update the widget silently as the change originated here
            self.spline_settings_widget.set_values(min_points_needed, degree)
            # Re-fit if possible
            if 'ref_x' in airfoil_data and 'ref_y' in airfoil_data and len(airfoil_data['ref_x']) >= 2:
                 try:
                     from models.airfoil_utils import fit_control_points
                     ref_x = airfoil_data['ref_x']
                     ref_y = airfoil_data['ref_y']
                     control_x, control_y = fit_control_points(ref_x, ref_y, min_points_needed, degree=degree)
                     airfoil_data['control_x'] = control_x
                     airfoil_data['control_y'] = control_y
                     self.status_bar.showMessage(f"Updated {self.current_airfoil} degree to {degree} and increased points to {min_points_needed}")
                 except Exception as e:
                     QMessageBox.critical(self, "Error", f"Failed to re-fit control points after degree change: {str(e)}")
                     self.status_bar.showMessage(f"Error re-fitting control points: {e}")
            else:
                 # If no ref points, just store and message
                 self.status_bar.showMessage(f"Set degree to {degree} for {self.current_airfoil}. Control points increased to {min_points_needed}.")
        else:
            # Degree changed, but current num_control_points is sufficient
            self.status_bar.showMessage(f"Set degree to {degree} for {self.current_airfoil}")

        # Store the new degree
        airfoil_data['degree'] = degree

        # Update plot and table
        self.plot_widget.update_plot(self.airfoils, self.airfoil_visibility)
        self.update_control_points_display() # Updates table and settings widget


# Required for compatibility during transition
if __name__ == "__main__":
    app = QApplication(sys.argv)
    window = MainWindow()
    window.show()
    sys.exit(app.exec_())
