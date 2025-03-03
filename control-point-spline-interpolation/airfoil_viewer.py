"""
Airfoil Viewer GUI - Contains the main application window and visualization components.
"""
import numpy as np
import matplotlib.pyplot as plt
from matplotlib.backends.backend_qt5agg import FigureCanvasQTAgg
from matplotlib.figure import Figure
from PyQt5 import QtWidgets, QtGui, QtCore
import os
import sys
import signal

from custom_toolbar import CustomNavigationToolbar
from airfoil_data import Airfoil

class AirfoilWindow(QtWidgets.QMainWindow):
    def __init__(self, airfoil):
        super().__init__()
        self.setWindowTitle("Airfoil Profile Viewer")
        self.setGeometry(100, 100, 900, 600)
        
        # Store airfoil data
        self.airfoil = airfoil
        
        # Initialize control point dragging variables
        # (moved to the beginning of __init__ to avoid access before definition)
        self.dragging_control_point = None  # Index of the control point being dragged
        self.control_point_radius = 0.02  # Radius for control point hit detection
        
        # Set the window icon
        icon_path = os.path.join(os.path.dirname(os.path.abspath(__file__)), 
                                "assets", "BezierAirfoilDesigner_icon.png")
        if os.path.exists(icon_path):
            app_icon = QtGui.QIcon(icon_path)
            self.setWindowIcon(app_icon)
            # Also set the application-wide icon
            QtWidgets.QApplication.setWindowIcon(app_icon)
        
        # Theme settings
        self.dark_mode = True  # Default to dark mode
        
        # Create central widget
        central_widget = QtWidgets.QWidget()
        self.setCentralWidget(central_widget)
        layout = QtWidgets.QVBoxLayout(central_widget)
        
        # Create matplotlib canvas
        self.fig = Figure(figsize=(8, 4))
        self.fig.patch.set_facecolor('#2e2e2e')  # Default to dark background
        self.canvas = FigureCanvasQTAgg(self.fig)
        layout.addWidget(self.canvas)
        
        # Use custom toolbar for better cursor control
        self.toolbar = CustomNavigationToolbar(self.canvas, self)
        
        # Create a horizontal layout for toolbar and buttons
        toolbar_layout = QtWidgets.QHBoxLayout()
        toolbar_layout.addWidget(self.toolbar)
        
        # Add normalize button
        self.normalize_button = QtWidgets.QPushButton("Normalize Airfoil")
        self.normalize_button.setFixedWidth(120)
        self.normalize_button.clicked.connect(self.toggle_normalization)
        toolbar_layout.addWidget(self.normalize_button)
        
        # Add spacer
        toolbar_layout.addSpacing(10)
        
        # Add spline controls group - SIMPLIFIED to only use B-splines
        spline_controls = QtWidgets.QGroupBox("B-Spline Controls")
        spline_layout = QtWidgets.QVBoxLayout(spline_controls)
        
        # Add degree control
        degree_layout = QtWidgets.QHBoxLayout()
        degree_label = QtWidgets.QLabel("Degree:")
        self.degree_spinner = QtWidgets.QSpinBox()
        self.degree_spinner.setMinimum(1)
        self.degree_spinner.setMaximum(10)
        self.degree_spinner.setValue(airfoil.spline_degree)
        self.degree_spinner.valueChanged.connect(self.change_spline_degree)
        degree_layout.addWidget(degree_label)
        degree_layout.addWidget(self.degree_spinner)
        
        # B-spline parameters
        bspline_params_layout = QtWidgets.QHBoxLayout()
        
        # Smoothing parameter
        smoothing_label = QtWidgets.QLabel("Smoothing:")
        self.smoothing_spinner = QtWidgets.QDoubleSpinBox()
        self.smoothing_spinner.setMinimum(0.0)
        self.smoothing_spinner.setMaximum(10.0)
        self.smoothing_spinner.setSingleStep(0.1)
        self.smoothing_spinner.setValue(self.airfoil.bspline_smoothing)
        self.smoothing_spinner.valueChanged.connect(self.change_bspline_smoothing)
        
        # Knot method dropdown
        knot_label = QtWidgets.QLabel("Knots:")
        self.knot_method_combo = QtWidgets.QComboBox()
        self.knot_method_combo.addItems(["Uniform", "Chord Length"])
        current_index = 0 if self.airfoil.bspline_knot_method == "uniform" else 1
        self.knot_method_combo.setCurrentIndex(current_index)
        self.knot_method_combo.currentIndexChanged.connect(self.change_knot_method)
        
        # Add to layout
        bspline_params_layout.addWidget(smoothing_label)
        bspline_params_layout.addWidget(self.smoothing_spinner)
        bspline_params_layout.addWidget(knot_label)
        bspline_params_layout.addWidget(self.knot_method_combo)
        
        # Add all layouts to spline controls group
        spline_layout.addLayout(degree_layout)
        spline_layout.addLayout(bspline_params_layout)
        
        # Add the spline controls to the toolbar layout
        toolbar_layout.addWidget(spline_controls)
        
        # Add spacer
        toolbar_layout.addSpacing(10)
        
        # Add dark mode toggle button
        self.dark_mode_toggle = QtWidgets.QPushButton("Light Mode")
        self.dark_mode_toggle.setCheckable(True)
        self.dark_mode_toggle.setChecked(True)  # Start checked since dark mode is default
        self.dark_mode_toggle.setFixedWidth(100)
        self.dark_mode_toggle.clicked.connect(self.toggle_theme)
        toolbar_layout.addWidget(self.dark_mode_toggle)
        
        # Add options for distance display
        toolbar_layout.addSpacing(10)
        self.show_distances_check = QtWidgets.QCheckBox("Show Distances")
        self.show_distances_check.setChecked(False)
        self.show_distances_check.stateChanged.connect(self.toggle_distances)
        toolbar_layout.addWidget(self.show_distances_check)
        
        # Add the toolbar layout to the main layout
        layout.addLayout(toolbar_layout)
        
        # Plot data
        self.ax = self.fig.add_subplot(111)
        
        # Plot points with orange markers and connected lines
        self.plot_data()
                
        # Calculate appropriate y-limits to ensure square appearance
        self.update_view_limits()
        
        # Configure grid
        self.ax.grid(True, linestyle='--', alpha=0.7, color='#555555')

        # Use auto locators for ticks that adjust with zoom level
        from matplotlib.ticker import AutoLocator, AutoMinorLocator
        
        # Set major ticks to auto adjust
        self.ax.xaxis.set_major_locator(AutoLocator())
        self.ax.yaxis.set_major_locator(AutoLocator())
        
        # Set minor ticks to auto adjust
        self.ax.xaxis.set_minor_locator(AutoMinorLocator())
        self.ax.yaxis.set_minor_locator(AutoMinorLocator())

        # Configure ticks
        self.ax.tick_params(axis='both', which='major', labelsize=8)
        self.ax.tick_params(axis='both', which='minor', length=2)
        self.ax.minorticks_on()  # Turn on minor ticks
        
        # Configure axes
        self.apply_theme()
        
        # Set aspect ratio to be equal
        self.ax.set_aspect('equal')
        
        # Adjust figure layout
        self.fig.tight_layout()
        
        # Enable pan tool by default
        self.enable_pan_by_default(self.toolbar)
        
        # Enable mouse wheel zooming
        self.enable_mouse_wheel_zoom(self.canvas, self.ax)
        
        # Store the default limits for reset functionality
        self.reset_default_view()

        # Properly handle system signals for clean shutdown
        self.setup_signal_handling()
        
        # Connect mouse events for control point dragging
        self.canvas.mpl_connect('button_press_event', self.on_mouse_press)
        self.canvas.mpl_connect('button_release_event', self.on_mouse_release)
        self.canvas.mpl_connect('motion_notify_event', self.on_mouse_move)
    
    def toggle_normalization(self):
        """Toggle between normalized and original airfoil data"""
        self.airfoil.is_normalized = not self.airfoil.is_normalized
        
        if self.airfoil.is_normalized:
            # Make sure normalized points are available
            if self.airfoil.normalized_points is None:
                self.airfoil.normalize()
            self.normalize_button.setText("Show Original")
        else:
            self.normalize_button.setText("Normalize Airfoil")
        
        # Regenerate control points after toggling normalization
        self.airfoil.generate_default_control_points()
            
        # Update the plot
        self.plot_data()
        self.update_view_limits()
        self.reset_default_view()  # Update default view limits for reset button
    
    def update_view_limits(self):
        """Update plot limits based on current data"""
        points = self.airfoil.get_points()
        
        # Calculate data bounds - FIX: properly get min and max separately
        x_min, x_max = np.min(points[:, 0]), np.max(points[:, 0])
        y_min = np.min(points[:, 1])  # Fixed: get y_min properly
        y_max = np.max(points[:, 1])  # Fixed: get y_max properly
        
        # Add margins
        x_margin = (x_max - x_min) * 0.1
        y_margin = (y_max - y_min) * 0.1
        
        # Set limits with margins
        plot_x_min = x_min - x_margin
        plot_x_max = x_max + x_margin
        plot_y_min = y_min - y_margin
        plot_y_max = y_max + y_margin
        
        # Make the aspect ratio square by adjusting y-limits
        x_range = plot_x_max - plot_x_min
        y_center = (plot_y_max + plot_y_min) / 2
        plot_y_min = y_center - x_range/2
        plot_y_max = y_center + x_range/2
        
        # Apply the new limits
        self.ax.set_xlim(plot_x_min, plot_x_max)
        self.ax.set_ylim(plot_y_min, plot_y_max)
        
        # Redraw
        self.canvas.draw()
    
    def reset_default_view(self):
        """Update the default view limits for the reset functionality"""
        self.default_xlim = self.ax.get_xlim()
        self.default_ylim = self.ax.get_ylim()
    
    def plot_data(self):
        """Plot the airfoil data points with appropriate colors based on theme"""
        self.ax.clear()
        
        # Ensure we have valid points before proceeding
        try:
            points = self.airfoil.get_points()
            if points is None or len(points) == 0:
                print("Warning: No airfoil points to plot")
                return
        except Exception as e:
            print(f"Error getting airfoil points: {e}")
            return
        
        # Choose colors based on the current theme
        if self.dark_mode:
            marker_color = '#ff8c40'  # Brighter orange for dark mode
            control_point_color = '#bbbbbb'  # Light grey for control points in dark mode
            control_line_color = '#999999'   # Medium grey for lines in dark mode
            selected_cp_color = '#42f5e3'    # Cyan color for selected control point
            spline_color = '#3399ff'         # Blue for spline curve in dark mode
            distance_color = 'white'  # White for distance lines in dark mode
        else:
            marker_color = '#ae4300'  # Dark orange color for light mode
            control_point_color = '#777777'  # Darker grey for control points in light mode
            control_line_color = '#aaaaaa'   # Medium grey for lines in light mode
            selected_cp_color = '#0077ff'    # Blue color for selected control point
            spline_color = '#0066cc'         # Darker blue for spline curve in light mode
            distance_color = 'black'  # Black for distance lines in light mode
        
        # Create a list to store legend handles and labels
        legend_handles = []
        legend_labels = []
            
        # Plot airfoil points with appropriate markers and connected lines
        try:
            airfoil_line = self.ax.plot(points[:, 0], points[:, 1], 
                    color=marker_color,
                    marker='o', 
                    linestyle='-',
                    markersize=3,
                    linewidth=1.0,
                    alpha=0.5)[0]  # Get the Line2D object
            legend_handles.append(airfoil_line)
            legend_labels.append('Airfoil Points')
        except Exception as e:
            print(f"Error plotting airfoil points: {e}")
        
        # Generate and plot spline curve from control points
        try:
            spline_points = self.airfoil.get_spline_points()
            if spline_points is not None and len(spline_points) > 0:
                spline_line = self.ax.plot(spline_points[:, 0], spline_points[:, 1],
                        color=spline_color,
                        linestyle='-',
                        linewidth=2.0)[0]
                legend_handles.append(spline_line)
                legend_labels.append(f'B-Spline (degree {self.airfoil.spline_degree})')
        except Exception as e:
            print(f"Error plotting spline points: {e}")
        
        # Plot control points and connecting lines
        try:
            control_points = self.airfoil.get_control_points()
            
            # Plot the connecting dashed line between control points
            control_line = self.ax.plot(control_points[:, 0], control_points[:, 1],
                    color=control_line_color,
                    linestyle='--',
                    linewidth=1.0)[0]
            legend_handles.append(control_line)
            legend_labels.append('Control Polygon')
            
            # Plot the control points with larger markers
            for i, cp in enumerate(control_points):
                # Use different color for the selected control point
                if i == self.dragging_control_point:
                    color = selected_cp_color
                    size = 80  # Make selected point larger
                else:
                    color = control_point_color
                    size = 50  # Regular size for other points
                    
                self.ax.scatter(cp[0], cp[1],
                        color=color,
                        s=size,
                        marker='o',
                        edgecolors='white' if self.dark_mode else 'black',
                        linewidths=1,
                        zorder=10)  # Higher zorder to draw on top
        except Exception as e:
            print(f"Error plotting control points: {e}")
        
        # If enabled, plot distances from airfoil points to spline
        if hasattr(self, 'show_distances_check') and self.show_distances_check.isChecked():
            try:
                # Force recalculation of distances - now using true orthogonal distances
                self.airfoil.calculate_distances_to_spline()
                
                # Get distances and closest points
                closest_points = self.airfoil.get_spline_closest_points()
                distances = self.airfoil.get_spline_distances()
                
                if (closest_points is not None and distances is not None and 
                    len(closest_points) == len(points)):
                    
                    # Plot lines connecting airfoil points to their closest points on the spline
                    # These lines now represent true orthogonal distances
                    dist_lines = []
                    
                    for i in range(len(points)):
                        # Skip points with very small distances or if data is invalid
                        if i >= len(distances) or i >= len(closest_points):
                            continue
                            
                        dist = distances[i]
                        p1 = points[i]
                        p2 = closest_points[i]
                        
                        if abs(dist) < 1e-4:
                            continue
                        
                        # Safe plotting - ensure coordinates are valid
                        if (np.isnan(p1[0]) or np.isnan(p1[1]) or 
                            np.isnan(p2[0]) or np.isnan(p2[1])):
                            continue
                        
                        # Plot distance line - this now represents the orthogonal distance
                        line = self.ax.plot([p1[0], p2[0]], [p1[1], p2[1]],
                                color=distance_color,
                                linestyle='-',
                                linewidth=0.5,
                                alpha=0.7,
                                zorder=5)[0]
                        dist_lines.append(line)
                    
                    # Add a single distance line to the legend
                    if dist_lines:
                        legend_handles.append(dist_lines[0])
                        legend_labels.append('Orthogonal Distance')
                        
                    # Calculate statistics - use absolute values for statistics
                    distances_abs = np.abs(distances)
                    if len(distances) > 0 and not np.all(distances == 0):
                        max_dist = np.max(distances_abs)
                        avg_dist = np.mean(distances_abs)
                        rms_dist = np.sqrt(np.mean(np.square(distances)))
                        
                        title = f"{self.airfoil.name} - "
                        title += "Normalized" if self.airfoil.is_normalized else "Original"
                        title += f" (Max: {max_dist:.4f}, Avg: {avg_dist:.4f}, RMS: {rms_dist:.4f})"
                    else:
                        title = f"{self.airfoil.name} - "
                        title += "Normalized" if self.airfoil.is_normalized else "Original"
                        title += " (No measurable distances)"
                else:
                    title = f"{self.airfoil.name} - "
                    title += "Normalized" if self.airfoil.is_normalized else "Original"
            except Exception as e:
                print(f"Error plotting distances: {e}")
        else:
            title = f"{self.airfoil.name} - "
            title += "Normalized" if self.airfoil.is_normalized else "Original"
        
        # Set the title
        self.ax.set_title(title, color='white' if self.dark_mode else 'black')
        
        # Add legend with all handles and labels
        if legend_handles and legend_labels:
            self.ax.legend(handles=legend_handles, labels=legend_labels, 
                        loc='upper right', fontsize='small')
        
        # Reapply grid and other settings
        self.apply_theme()
        self.ax.set_aspect('equal')
        self.fig.tight_layout()
        
        # Redraw the plot
        self.canvas.draw()
    
    def on_mouse_press(self, event):
        """Handle mouse press events for control point dragging"""
        # Only handle events in the plot area when left button is pressed
        if event.inaxes != self.ax or event.button != 1:
            return
        
        # Check if the toolbar is in navigation mode - UPDATED to use get_mode()
        if self.toolbar.get_mode() != "":
            return  # Don't handle dragging during navigation operations
        
        # Get control points
        control_points = self.airfoil.get_control_points()
        
        # Check if a control point is clicked
        for i, cp in enumerate(control_points):
            # First or last control point (airfoil endpoints) cannot be moved
            if i == 0 or i == len(control_points) - 1:
                continue
                
            # Calculate distance between mouse click and control point
            dist = np.sqrt((cp[0] - event.xdata) ** 2 + (cp[1] - event.ydata) ** 2)
            
            # If click is within control point radius, select it for dragging
            if dist < self.control_point_radius:
                self.dragging_control_point = i
                self.canvas.setCursor(QtGui.QCursor(QtCore.Qt.ClosedHandCursor))
                self.plot_data()  # Redraw to highlight selected control point
                break
    
    def on_mouse_release(self, event):
        """Handle mouse release events for control point dragging"""
        if self.dragging_control_point is not None:
            self.dragging_control_point = None
            self.canvas.setCursor(QtGui.QCursor(QtCore.Qt.ArrowCursor))
            self.plot_data()  # Redraw to remove highlight
    
    def on_mouse_move(self, event):
        """Handle mouse move events for control point dragging"""
        if self.dragging_control_point is None or event.inaxes != self.ax:
            return
        
        # Update the position of the dragged control point
        self.airfoil.update_control_point(self.dragging_control_point, [event.xdata, event.ydata])
        
        # Redraw the plot with the updated control point position
        self.plot_data()
    
    def apply_theme(self):
        """Apply the current theme (dark or light) to the plot and application"""
        # Apply theme to matplotlib plot
        if self.dark_mode:
            # Dark theme for matplotlib
            self.fig.patch.set_facecolor('#2e2e2e')
            self.ax.set_facecolor('#2e2e2e')
            grid_color = '#555555'
            text_color = 'white'
            spine_color = '#555555'
            
            # Dark theme for Qt application
            dark_palette = QtGui.QPalette()
            dark_palette.setColor(QtGui.QPalette.Window, QtGui.QColor(53, 53, 53))
            dark_palette.setColor(QtGui.QPalette.WindowText, QtCore.Qt.white)
            dark_palette.setColor(QtGui.QPalette.Base, QtGui.QColor(35, 35, 35))
            dark_palette.setColor(QtGui.QPalette.AlternateBase, QtGui.QColor(53, 53, 53))
            dark_palette.setColor(QtGui.QPalette.ToolTipBase, QtCore.Qt.white)
            dark_palette.setColor(QtGui.QPalette.ToolTipText, QtCore.Qt.white)
            dark_palette.setColor(QtGui.QPalette.Text, QtCore.Qt.white)
            dark_palette.setColor(QtGui.QPalette.Button, QtGui.QColor(53, 53, 53))
            dark_palette.setColor(QtGui.QPalette.ButtonText, QtCore.Qt.white)
            dark_palette.setColor(QtGui.QPalette.BrightText, QtCore.Qt.red)
            dark_palette.setColor(QtGui.QPalette.Highlight, QtGui.QColor(142, 45, 197).lighter())
            dark_palette.setColor(QtGui.QPalette.HighlightedText, QtCore.Qt.black)
            
            # Set the dark palette
            QtWidgets.QApplication.setPalette(dark_palette)
            
            # Additional stylesheet for specific controls
            dark_stylesheet = """
            QToolButton { 
                background-color: #444444; 
                border: none;
                border-radius: 2px;
                padding: 2px;
            }
            QToolButton:hover {
                background-color: #666666;
            }
            QToolButton:pressed {
                background-color: #555555;
            }
            QPushButton {
                background-color: #444444;
                color: white;
                border: 1px solid #666666;
                border-radius: 3px;
                padding: 4px;
            }
            QPushButton:hover {
                background-color: #555555;
            }
            QPushButton:pressed {
                background-color: #333333;
            }
            QPushButton:checked {
                background-color: #666666;
            }
            """
            QtWidgets.QApplication.instance().setStyleSheet(dark_stylesheet)
        else:
            # Light theme for matplotlib
            self.fig.patch.set_facecolor('white')
            self.ax.set_facecolor('white')
            grid_color = '#cccccc'
            text_color = 'black'
            spine_color = 'black'
            
            # Light theme for Qt application - default palette
            QtWidgets.QApplication.setPalette(QtWidgets.QApplication.style().standardPalette())
            
            # Reset stylesheet
            QtWidgets.QApplication.instance().setStyleSheet("")
        
        # Configure grid
        self.ax.grid(True, linestyle='--', alpha=0.7, color=grid_color)
        
        # Configure axes text color
        self.ax.tick_params(axis='both', which='major', colors=text_color, labelsize=8)
        self.ax.tick_params(axis='both', which='minor', colors=text_color, length=2)
        
        # Configure spines
        for spine in self.ax.spines.values():
            spine.set_linewidth(0.5)
            spine.set_color(spine_color)
        
        # Update title color if it exists
        if self.ax.get_title():
            self.ax.title.set_color(text_color)
    
    def toggle_theme(self):
        """Toggle between dark and light mode"""
        self.dark_mode = self.dark_mode_toggle.isChecked()
        
        # Update button text
        if self.dark_mode:
            self.dark_mode_toggle.setText("Light Mode")
        else:
            self.dark_mode_toggle.setText("Dark Mode")
        
        # Apply the theme and redraw
        self.apply_theme()
        self.plot_data()
        
    def enable_pan_by_default(self, toolbar):
        """Enable the pan tool by default when the application starts."""
        # Simulate clicking the pan button
        toolbar.pan()
        
        # Add reset view action
        reset_action = QtWidgets.QAction("Reset View", self)
        reset_action.triggered.connect(self.reset_view)
        toolbar.addAction(reset_action)
    
    def enable_mouse_wheel_zoom(self, canvas, ax):
        """Enable zooming with the mouse wheel."""
        def zoom_function(event):
            # Get the current x and y limits
            current_xlim = ax.get_xlim()
            current_ylim = ax.get_ylim()
            
            # Get mouse position
            xdata = event.xdata
            ydata = event.ydata
            if xdata is None or ydata is None:
                return
                
            # Set the zoom factor
            base_scale = 1.2
            
            # Zoom direction based on scroll direction
            if event.button == 'up':
                scale_factor = 1 / base_scale
            elif event.button == 'down':
                scale_factor = base_scale
            else:
                scale_factor = 1
                
            # Calculate new limits
            new_width = (current_xlim[1] - current_xlim[0]) * scale_factor
            new_height = (current_ylim[1] - current_ylim[0]) * scale_factor
            
            # Set new limits while preserving the center point under cursor
            rel_x = (xdata - current_xlim[0]) / (current_xlim[1] - current_xlim[0])
            rel_y = (ydata - current_ylim[0]) / (current_ylim[1] - current_ylim[0])
            
            ax.set_xlim([xdata - new_width * rel_x,
                       xdata + new_width * (1 - rel_x)])
            ax.set_ylim([ydata - new_height * rel_y,
                       ydata + new_height * (1 - rel_y)])
            
            # Redraw the figure
            canvas.draw_idle()
            
        # Connect the scroll event to the function
        canvas.mpl_connect('scroll_event', zoom_function)
    
    def reset_view(self):
        """Reset the view to the default limits."""
        self.ax.set_xlim(self.default_xlim)
        self.ax.set_ylim(self.default_ylim)
        self.canvas.draw()

    def setup_signal_handling(self):
        """Set up signal handlers for clean shutdown"""
        # Handle SIGINT (Ctrl+C) and SIGTERM
        if sys.platform != 'win32':  # Windows doesn't support POSIX signals
            signal.signal(signal.SIGINT, self.handle_signal)
            signal.signal(signal.SIGTERM, self.handle_signal)
    
    def handle_signal(self, signum, frame):
        """Handle signals by gracefully shutting down the application"""
        print(f"Signal {signum} received. Shutting down...")
        QtWidgets.QApplication.quit()
    
    def closeEvent(self, event):
        """Handle window close event for a clean shutdown"""
        # You could add any cleanup code here if needed
        event.accept()
    
    def change_spline_degree(self, degree):
        """Change the degree of the B-spline curve"""
        self.airfoil.set_spline_degree(degree)
        # Recalculate distances when the spline changes
        self.airfoil.calculate_distances_to_spline()
        self.plot_data()  # Redraw with new curve
    
    def toggle_distances(self):
        """Toggle the display of distances between airfoil points and spline"""
        self.plot_data()  # Just redraw with current state
    
    def change_bspline_smoothing(self, value):
        """Change the B-spline smoothing parameter"""
        self.airfoil.set_bspline_smoothing(value)
        self.plot_data()
    
    def change_knot_method(self, index):
        """Change the B-spline knot parameterization method"""
        method = "uniform" if index == 0 else "chord"
        self.airfoil.set_bspline_knot_method(method)
        self.plot_data()
